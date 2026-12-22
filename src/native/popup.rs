//! The quick view owns a small, short-lived swap chain. Opening it does not
//! recreate the full dashboard or start a second set of background workers.
use super::*;
use windows_sys::Win32::Foundation::{POINT, RECT};
use winit::{platform::windows::CornerPreference, window::WindowLevel};

pub(super) struct Popup {
    display: Display,
    ctx: egui::Context,
    logo: egui::TextureHandle,
    input: egui_winit::State,
    shown: bool,
    focused: bool,
    pub window: Window,
}

fn bounds(
    anchor: POINT,
    work: RECT,
    scale: f64,
) -> (PhysicalPosition<i32>, PhysicalSize<u32>, f32) {
    let edge = (10. * scale).round() as i32;
    let sw = (work.right - work.left - 2 * edge).max(1);
    let sh = (work.bottom - work.top - 2 * edge).max(1);
    let dpi = scale.min(f64::from(sw) / 400.).min(f64::from(sh) / 482.);
    let w = (400. * dpi).round() as i32;
    let h = (482. * dpi).round() as i32;
    let x = anchor.x - w / 2;
    let y = if anchor.y < work.top + (work.bottom - work.top) / 2 {
        anchor.y + edge
    } else {
        anchor.y - h - edge
    };
    let pos = PhysicalPosition::new(
        x.min(work.right - w - edge).max(work.left + edge),
        y.min(work.bottom - h - edge).max(work.top + edge),
    );
    (
        pos,
        PhysicalSize::new(w as u32, h as u32),
        (dpi / scale) as f32,
    )
}

impl Popup {
    pub fn new(
        events: &ActiveEventLoop,
        proxy: EventLoopProxy<Wake>,
        main: &Desktop,
        anchor: POINT,
    ) -> Result<Self> {
        let work = shell::work_area(anchor).context("Work area")?;
        let attrs = Window::default_attributes()
            .with_title("GitLuneo Mini")
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_skip_taskbar(true)
            .with_undecorated_shadow(true)
            .with_corner_preference(CornerPreference::Round)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(work.left, work.top))
            .with_inner_size(LogicalSize::new(400., 482.))
            .with_theme(Some(Theme::Dark));
        let window = events.create_window(attrs)?;
        let (position, size, zoom) = bounds(anchor, work, window.scale_factor());
        let _ = window.request_inner_size(size);
        window.set_outer_position(position);

        let ctx = egui::Context::default();
        ctx.set_fonts(main.ctx.fonts(|f| f.lock().fonts.definitions().clone()));
        ctx.set_style(main.ctx.style());
        ctx.set_zoom_factor(zoom);
        ctx.set_request_repaint_callback(move |request| {
            if let Some(t) = Instant::now().checked_add(request.delay) {
                let _ = proxy.send_event(Wake::Popup(t));
            }
        });
        let logo = App::load_logo(&ctx);
        let input = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            Some(Theme::Dark),
            Some(8192),
        );
        let device = if let Some(d) = &main.display {
            d.device.clone()
        } else {
            Display::device(D3D_DRIVER_TYPE_WARP)
                .or_else(|_| Display::device(D3D_DRIVER_TYPE_HARDWARE))?
        };
        let display = Display::attach(&window, device)?;
        Ok(Self {
            display,
            ctx,
            logo,
            input,
            window,
            shown: false,
            focused: false,
        })
    }

    pub fn event(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::Focused(true) => self.focused = true,
            WindowEvent::Focused(false) if self.focused => return true,
            WindowEvent::CloseRequested => return true,
            _ => {}
        }
        let response = self.input.on_window_event(&self.window, event);
        if response.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            self.window.request_redraw();
        }
        false
    }

    pub fn paint(&mut self, app: &mut App) -> Result<(Option<Instant>, Option<Mini>)> {
        let win = &self.window;
        let mut raw = self.input.take_egui_input(win);
        egui_winit::update_viewport_info(
            raw.viewports.entry(egui::ViewportId::ROOT).or_default(),
            &self.ctx,
            win,
            !self.shown,
        );
        let mut action = None;
        let output = self.ctx.run(raw, |ctx| {
            let cmd = app.mini(ctx, self.logo.id());
            if cmd.is_some() {
                action = cmd;
            }
        });
        let (graphics, platform, viewports) = egui_directx11::split_output(output);
        self.input.handle_platform_output(win, platform);
        self.display.render(win, &self.ctx, graphics)?;
        #[cfg(feature = "qa")]
        if let Some(dir) = std::env::var_os("GITLUNEO_QA") {
            crate::qa::screenshot(
                std::path::PathBuf::from(dir).join("mini.ppm"),
                &self.display.read_pixels()?,
            );
            return Ok((None, None));
        }
        // SAFETY: this window is alive and rendering on it just completed.
        unsafe {
            self.display.swap.Present(1, DXGI_PRESENT(0)).ok()?;
        }
        if !self.shown {
            self.shown = true;
            win.set_visible(true);
            shell::foreground(win);
            win.request_redraw();
        }
        let next = viewports
            .get(&egui::ViewportId::ROOT)
            .and_then(|v| Instant::now().checked_add(v.repaint_delay));
        Ok((next, action))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits_left_monitor_top_or_bottom_taskbar_and_small_displays() {
        let work = RECT {
            left: -1600,
            top: 40,
            right: 0,
            bottom: 854,
        };
        for scale in [1., 1.5, 2.5] {
            for y in [10, 890] {
                let (p, size, zoom) = bounds(POINT { x: -8, y }, work, scale);
                assert!(p.x > work.left && p.x + (size.width as i32) < work.right);
                assert!(p.y > work.top && p.y + (size.height as i32) < work.bottom);
                assert!(zoom > 0. && zoom <= 1.);
                if scale == 1. {
                    assert_eq!(p.y, if y < 40 { 50 } else { 362 });
                }
            }
        }
    }
}
