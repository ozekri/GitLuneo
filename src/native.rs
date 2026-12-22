//! Windows renderer. Keep the device and the UI on the event-loop thread.
//! Workers wake the loop by posting a deadline; an idle window never polls.
mod popup;
mod shell;
use super::{App, Page, inbox::Mini, moon};
use anyhow::{Context, Result, bail};
use popup::Popup;
use shell::Command;
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
    },
    core::{BOOL, Interface, w},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    platform::windows::WindowAttributesExtWindows,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Icon, Theme, Window, WindowId},
};

#[derive(Clone, Copy, Debug)]
enum Wake {
    Main(Instant),
    Popup(Instant),
    Shell(Command),
}

struct Display {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap: IDXGISwapChain,
    view: Option<ID3D11RenderTargetView>,
    renderer: egui_directx11::Renderer,
    size: PhysicalSize<u32>,
}
impl Drop for Display {
    fn drop(&mut self) {
        // SAFETY: release bound views before the renderer and swap chain.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
    }
}
impl Display {
    fn device(driver: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
        let mut device = None;
        // SAFETY: the single output pointer refers to a live local. Use the
        // normal thread-safe device, not the single-threaded creation flag.
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        device.context("Direct3D 11")
    }
    fn attach(window: &Window, device: ID3D11Device) -> Result<Self> {
        let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
            bail!(tr!("Win32 required", "Win32 requis"))
        };
        let hwnd = HWND(handle.hwnd.get() as _);
        let size = window.inner_size();
        let desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC {
                Width: size.width,
                Height: size.height,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
                ..Default::default()
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 1,
            OutputWindow: hwnd,
            Windowed: BOOL(1),
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            ..Default::default()
        };
        let mut swap = None;
        // SAFETY: the HWND stays alive for the lifetime of the swap chain.
        // This is the only thread that touches the immediate context.
        let context = unsafe {
            let factory = device
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .GetParent::<IDXGIFactory>()?;
            factory.CreateSwapChain(&device, &desc, &mut swap).ok()?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
            device.GetImmediateContext()?
        };
        let swap = swap.context("DXGI")?;
        let renderer = egui_directx11::Renderer::new(&device)?;
        Ok(Self {
            device,
            context,
            swap,
            view: None,
            renderer,
            size,
        })
    }
    fn render(
        &mut self,
        win: &Window,
        ctx: &egui::Context,
        output: egui_directx11::RendererOutput,
    ) -> Result<()> {
        let size = win.inner_size();
        if self.size != size {
            self.view = None;
            // SAFETY: release all views of the old back buffer before resizing.
            unsafe {
                self.context.ClearState();
                self.swap.ResizeBuffers(
                    1,
                    size.width,
                    size.height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
            }
            self.size = size;
        }
        if self.view.is_none() {
            // SAFETY: the swap chain always has buffer zero in RGBA format.
            unsafe {
                let target = self.swap.GetBuffer::<ID3D11Texture2D>(0)?;
                self.device
                    .CreateRenderTargetView(&target, None, Some(&mut self.view))?;
            }
        }
        let view = self
            .view
            .as_ref()
            .context(tr!("Display unavailable", "Écran indisponible"))?;
        // SAFETY: the view and immediate context share a live device.
        unsafe {
            self.context
                .ClearRenderTargetView(view, &[0.004, 0.005, 0.008, 1.]);
        }
        self.renderer
            .render(&self.context, view, ctx, output, win.scale_factor() as f32)?;
        Ok(())
    }
    #[cfg(feature = "qa")]
    fn read_pixels(&self) -> Result<egui::ColorImage> {
        // SAFETY: staging texture matches the back buffer, CPU reads only
        // the mapped RGBA bytes of each row, before Unmap, on this thread.
        unsafe {
            let target = self.swap.GetBuffer::<ID3D11Texture2D>(0)?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            target.GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            self.device
                .CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging = staging.context(tr!("Copy", "copie"))?;
            self.context.CopyResource(&staging, &target);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let (w, h) = (desc.Width as usize, desc.Height as usize);
            let mut bytes = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let row = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                bytes.extend_from_slice(std::slice::from_raw_parts(row, w * 4));
            }
            self.context.Unmap(&staging, 0);
            Ok(egui::ColorImage::from_rgba_unmultiplied([w, h], &bytes))
        }
    }
}

// The first frame can be displayed while the hardware driver loads.
// Replay texture updates once so text and the logo survive the switch.
#[derive(Default)]
struct Bootstrap {
    gpu: Option<std::sync::mpsc::Receiver<Option<ID3D11Device>>>,
    atlas: egui::TexturesDelta,
    frames: u32,
}
impl Bootstrap {
    fn begin(&mut self, ctx: egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        if std::thread::Builder::new()
            .name("renderer".into())
            .spawn(move || {
                let device = Display::device(D3D_DRIVER_TYPE_HARDWARE).ok();
                let _ = tx.send(device);
                ctx.request_repaint();
            })
            .is_ok()
        {
            self.gpu = Some(rx);
        }
    }
    fn poll(&mut self, win: &Window, delta: &mut egui::TexturesDelta) -> (Option<Display>, bool) {
        use std::sync::mpsc::TryRecvError;
        if let Some(rx) = &self.gpu {
            match rx.try_recv() {
                Ok(Some(device)) => {
                    if let Ok(display) = Display::attach(win, device) {
                        self.atlas.append(std::mem::take(delta));
                        *delta = std::mem::take(&mut self.atlas);
                        #[cfg(feature = "qa")]
                        crate::qa::mark("accelerated");
                        return (Some(display), true);
                    }
                    return (None, true);
                }
                Ok(None) | Err(TryRecvError::Disconnected) => return (None, true),
                Err(TryRecvError::Empty) => {}
            }
        }
        self.frames += 1;
        if self.frames > 360 {
            return (None, true);
        }
        self.atlas.append(delta.clone());
        (None, false)
    }
}

struct Desktop {
    tray: Option<shell::Tray>,
    hidden: bool,
    display: Option<Display>,
    bootstrap: Option<Bootstrap>,
    input: egui_winit::State,
    app: App,
    ctx: egui::Context,
    shown: bool,
    window: Window,
}
impl Desktop {
    fn new(events: &ActiveEventLoop, proxy: EventLoopProxy<Wake>) -> Result<Self> {
        // Font loading, the SQLite snapshot and device creation are independent.
        let ctx = egui::Context::default();
        let main_proxy = proxy.clone();
        ctx.set_request_repaint_callback(move |request| {
            if let Some(t) = Instant::now().checked_add(request.delay) {
                let _ = main_proxy.send_event(Wake::Main(t));
            }
        });
        let app_ctx = ctx.clone();
        let startup = std::thread::Builder::new()
            .name("workspace".into())
            .spawn(move || App::new(&app_ctx))?;
        #[cfg(feature = "qa")]
        crate::qa::mark("app init");
        #[cfg(feature = "qa")]
        let mode = std::env::var("GITLUNEO_RENDER").unwrap_or_default();
        #[cfg(not(feature = "qa"))]
        let mode = "";
        let first = if mode == "hardware" {
            D3D_DRIVER_TYPE_HARDWARE
        } else {
            D3D_DRIVER_TYPE_WARP
        };
        let prep = std::thread::Builder::new()
            .name("display".into())
            .spawn(move || Display::device(first))?;
        let monitor = events.primary_monitor();
        let mut attrs = Window::default_attributes()
            .with_visible(false)
            .with_title("GitLuneo")
            .with_class_name(shell::class_name())
            .with_min_inner_size(LogicalSize::new(940., 640.))
            .with_inner_size(LogicalSize::new(1250., 810.))
            .with_theme(Some(Theme::Dark))
            .with_window_icon(Some(Icon::from_rgba(moon::pixels(64), 64, 64)?));
        if let Some(m) = monitor {
            let size = m.size().to_logical::<f64>(m.scale_factor());
            let w = (size.width - 64.).clamp(940., 1250.);
            let h = (size.height - 114.).clamp(640., 810.);
            let origin = m.position();
            attrs =
                attrs
                    .with_inner_size(LogicalSize::new(w, h))
                    .with_position(PhysicalPosition::new(
                        origin.x + ((size.width - w) * m.scale_factor() * 0.5) as i32,
                        origin.y + ((size.height - h) * m.scale_factor() * 0.42) as i32,
                    ));
        }
        let window = events.create_window(attrs)?;
        #[cfg(feature = "qa")]
        crate::qa::mark("window");
        let (display, bootstrap) = match prep
            .join()
            .ok()
            .and_then(Result::ok)
            .and_then(|d| Display::attach(&window, d).ok())
        {
            Some(d) => (
                d,
                if mode.is_empty() {
                    Some(Bootstrap::default())
                } else {
                    None
                },
            ),
            None => (
                Display::attach(&window, Display::device(D3D_DRIVER_TYPE_HARDWARE)?)?,
                None,
            ),
        };
        #[cfg(feature = "qa")]
        crate::qa::mark("device");
        let input = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            Some(Theme::Dark),
            Some(8192),
        );
        let app = startup.join().ok().context(tr!(
            "Could not load the workspace",
            "Le chargement de l’espace de travail a échoué"
        ))?;
        #[cfg(feature = "qa")]
        crate::qa::mark("ready");
        let tray = shell::Tray::new(&window, proxy);
        Ok(Self {
            tray,
            hidden: false,
            display: Some(display),
            input,
            app,
            ctx,
            window,
            shown: false,
            bootstrap,
        })
    }
    fn sleep(&mut self) {
        self.app.set_background(true);
        self.bootstrap = None;
        self.display = None;
        self.ctx.request_repaint();
    }

    fn hide(&mut self) {
        if self.app.inbox.tray_available {
            self.hidden = true;
            self.window.set_visible(false);
            self.sleep();
        }
    }

    fn restore(&mut self) {
        self.app.set_background(false);
        if self.hidden {
            self.hidden = false;
            self.window.set_visible(true);
        }
        if self.window.is_minimized() == Some(true) {
            self.window.set_minimized(false);
        }
        shell::foreground(&self.window);
        self.window.request_redraw();
    }

    // Consume worker messages and schedule the next deadline. No view tree,
    // rendering, animation or DXGI device is needed while the window sleeps.
    fn background(&mut self, events: &ActiveEventLoop) -> Option<Instant> {
        let input = egui::RawInput {
            focused: false,
            ..Default::default()
        };
        let out = self.ctx.run(input, |ctx| {
            self.app.tick(ctx);
            self.app.update_tick(ctx);
        });
        if self.app.updates.closing() {
            events.exit();
        }
        let view = out.viewport_output.get(&egui::ViewportId::ROOT)?;
        Instant::now().checked_add(view.repaint_delay)
    }

    fn paint(&mut self, events: &ActiveEventLoop) -> Result<Option<Instant>> {
        let win = &self.window;
        if win.inner_size().width == 0 || win.inner_size().height == 0 {
            return Ok(None);
        }
        let restoring = self.display.is_none();
        if restoring {
            let attach = |driver| Display::attach(win, Display::device(driver)?);
            self.display =
                Some(attach(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| attach(D3D_DRIVER_TYPE_WARP))?);
            self.app.logo = App::load_logo(&self.ctx);
            self.app.landscape = crate::landscape::create(&self.ctx);
        }
        let mut raw = self.input.take_egui_input(win);
        egui_winit::update_viewport_info(
            raw.viewports.entry(egui::ViewportId::ROOT).or_default(),
            &self.ctx,
            win,
            !self.shown,
        );
        let out = self.ctx.run(raw, |ctx| self.app.render(ctx));
        #[cfg(feature = "qa")]
        if !self.shown {
            crate::qa::mark("first layout");
        }
        let (mut graphics, platform, viewports) = egui_directx11::split_output(out);
        if restoring {
            // A fresh device needs the entire atlas, not just this frame's delta.
            let delta = &mut graphics.textures_delta.set;
            let atlas = egui::TextureId::default();
            delta.retain(|(id, _)| *id != atlas);
            delta.insert(
                0,
                (
                    atlas,
                    egui::epaint::ImageDelta::full(
                        self.ctx.fonts(|f| f.image()),
                        egui::TextureOptions::LINEAR,
                    ),
                ),
            );
        }
        if let Some(first) = &mut self.bootstrap {
            let (display, done) = first.poll(win, &mut graphics.textures_delta);
            if let Some(gpu) = display {
                self.display = Some(gpu);
            }
            if done {
                self.bootstrap = None;
            }
        }
        self.input.handle_platform_output(win, platform);
        let display = self.display.as_mut().expect("display ready");
        display.render(win, &self.ctx, graphics)?;
        let mut next = None;
        if let Some(v) = viewports.get(&egui::ViewportId::ROOT) {
            next = Instant::now().checked_add(v.repaint_delay);
            for cmd in &v.commands {
                match cmd {
                    egui::ViewportCommand::Close => events.exit(),
                    egui::ViewportCommand::RequestPaste => {
                        let value = self.input.clipboard_text().unwrap_or_default();
                        self.input
                            .egui_input_mut()
                            .events
                            .push(egui::Event::Paste(value));
                        win.request_redraw();
                    }
                    egui::ViewportCommand::InnerSize(s) => {
                        let _ = win.request_inner_size(LogicalSize::new(s.x, s.y));
                    }
                    #[cfg(feature = "qa")]
                    egui::ViewportCommand::Screenshot(user_data) => {
                        let image = display.read_pixels()?;
                        self.input
                            .egui_input_mut()
                            .events
                            .push(egui::Event::Screenshot {
                                viewport_id: egui::ViewportId::ROOT,
                                user_data: user_data.clone(),
                                image: std::sync::Arc::new(image),
                            });
                        win.request_redraw();
                    }
                    _ => {}
                }
            }
        }
        // SAFETY: rendering completed on the immediate device context.
        unsafe {
            display.swap.Present(1, DXGI_PRESENT(0)).ok()?;
        }
        if !self.shown {
            self.shown = true;
            #[cfg(feature = "qa")]
            let show = std::env::var_os("GITLUNEO_QA").is_none();
            #[cfg(not(feature = "qa"))]
            let show = true;
            if show {
                win.set_visible(true);
            }
            win.request_redraw();
            #[cfg(feature = "qa")]
            crate::qa::mark("visible");
            if let Some(bootstrap) = &mut self.bootstrap {
                bootstrap.begin(self.ctx.clone());
            }
            self.app.after_first_frame(&self.ctx);
        }
        Ok(next)
    }
}
struct Loop {
    popup: Option<Popup>,
    desktop: Option<Desktop>,
    proxy: EventLoopProxy<Wake>,
    last_double: Option<Instant>,
    next_popup: Option<Instant>,
    next: Option<Instant>,
    error: Option<anyhow::Error>,
}

fn schedule(slot: &mut Option<Instant>, t: Instant) {
    *slot = Some(slot.map_or(t, |n| n.min(t)));
}

fn gallery() -> bool {
    #[cfg(feature = "qa")]
    {
        std::env::var_os("GITLUNEO_QA").is_some()
    }
    #[cfg(not(feature = "qa"))]
    {
        false
    }
}

impl Loop {
    fn dismiss(&mut self) {
        self.popup = None;
        self.next_popup = None;
        if let Some(d) = &mut self.desktop {
            d.app.inbox.popup_open = false;
        }
    }

    fn quit(&mut self, events: &ActiveEventLoop) {
        self.dismiss();
        let Some(d) = &mut self.desktop else { return };
        if let Some(flow) = d.app.accounts.as_ref().and_then(|a| a.flow.as_ref()) {
            flow.cancel();
        }
        if d.app.running.is_some() {
            d.app.confirm_exit = true;
            d.restore();
        } else {
            events.exit();
        }
    }

    fn mini(&mut self, events: &ActiveEventLoop, from_bell: bool) {
        if self.popup.is_some() {
            // Explorer may report both a mouse-up and NIN_SELECT for one
            // gesture. A second shell activation must not dismiss the view.
            if from_bell {
                self.dismiss();
            }
            return;
        }
        let Some(d) = &mut self.desktop else { return };
        if d.app.accounts.is_some() || d.app.has_modal() || d.app.new_branch.is_some() {
            d.restore();
            return;
        }
        let anchor = if from_bell {
            shell::cursor()
        } else {
            d.tray
                .as_ref()
                .map_or_else(shell::cursor, shell::Tray::anchor)
        };
        match Popup::new(events, self.proxy.clone(), d, anchor) {
            Ok(popup) => {
                d.app.inbox.popup_open = true;
                self.popup = Some(popup);
                self.paint_popup();
            }
            Err(_) => {
                d.app.note(
                    tr!(
                        "Could not open the mini dashboard.",
                        "Impossible d’ouvrir le mini-tableau de bord."
                    )
                    .into(),
                );
                d.restore();
            }
        }
    }

    fn paint_popup(&mut self) {
        let (Some(popup), Some(d)) = (&mut self.popup, &mut self.desktop) else {
            return;
        };
        let unread = d.app.inbox.unread();
        let result = popup.paint(&mut d.app);
        if d.app.inbox.unread() != unread {
            schedule(&mut self.next, Instant::now());
        }
        let action = match result {
            Ok((next, action)) => {
                self.next_popup = next;
                let Some(action) = action else { return };
                action
            }
            Err(_) => Mini::Open,
        };
        self.dismiss();
        if matches!(action, Mini::Close) {
            return;
        }
        let Some(d) = &mut self.desktop else { return };
        d.restore();
        if d.app.accounts.is_none() && !d.app.has_modal() {
            match action {
                Mini::Settings => d.app.page = Page::Notifications,
                Mini::Go(id) => d.app.follow_notice(id),
                _ => {}
            }
        }
    }

    fn command(&mut self, events: &ActiveEventLoop, cmd: Command) {
        match cmd {
            Command::Exit => self.quit(events),
            Command::Context => {
                self.dismiss();
                if let Some(d) = &self.desktop
                    && let Some(tray) = &d.tray
                    && let Some(item) = tray.menu(d.app.prefs.alerts.desktop)
                {
                    self.command(events, item);
                }
            }
            Command::Mini => {
                if self
                    .last_double
                    .is_none_or(|t| t.elapsed() > Duration::from_millis(300))
                {
                    self.mini(events, false);
                }
            }
            Command::Open | Command::Double | Command::Settings => {
                self.dismiss();
                if cmd == Command::Double {
                    self.last_double = Some(Instant::now());
                }
                if let Some(d) = &mut self.desktop {
                    if cmd == Command::Settings
                        && d.app.accounts.is_none()
                        && !d.app.has_modal()
                        && d.app.new_branch.is_none()
                    {
                        d.app.page = Page::Notifications;
                    }
                    d.restore();
                }
            }
            Command::Mute => {
                if let Some(d) = &mut self.desktop {
                    d.app.prefs.alerts.desktop = !d.app.prefs.alerts.desktop;
                    d.app.alerts_changed();
                    schedule(&mut self.next, Instant::now());
                }
            }
            Command::Restart => {
                if let Some(tray) = self.desktop.as_mut().and_then(|d| d.tray.as_mut()) {
                    tray.restart();
                    schedule(&mut self.next, Instant::now());
                }
            }
        }
    }

    fn service(&mut self, events: &ActiveEventLoop) {
        let Some(d) = &mut self.desktop else { return };
        if gallery() {
            d.app.inbox.tray_available = true;
            #[cfg(feature = "qa")]
            if std::mem::take(&mut d.app.inbox.open_mini) {
                let mut p = Popup::new(events, self.proxy.clone(), d, shell::cursor()).unwrap();
                for _ in 0..3 {
                    p.paint(&mut d.app).unwrap();
                }
            }
            return;
        }
        let app = &mut d.app;
        let old = app.inbox.tray_available;
        app.inbox.tray_available =
            app.prefs.onboarded && d.tray.as_mut().is_some_and(|t| t.sync(app.inbox.unread()));
        if !app.prefs.onboarded
            && let Some(tray) = &mut d.tray
        {
            tray.remove();
        }
        let quiet = app.accounts.is_some()
            || app.inbox.popup_open
            || (!app.inbox.sleeping && d.window.has_focus());
        let test = app.inbox.test_alert;
        if let Some(body) = app.inbox.balloon(&app.prefs, quiet, Instant::now()) {
            let sent = d.tray.as_ref().is_some_and(|tray| tray.notify(&body));
            #[cfg(feature = "qa")]
            crate::qa::mark(if sent {
                "shell notification accepted"
            } else {
                "shell notification failed"
            });
            if test {
                app.note(
                    if sent {
                        tr!(
                            "Test sent. Windows may silence notifications.",
                            "Test envoyé. Windows peut masquer les notifications."
                        )
                    } else {
                        tr!(
                            "Windows notifications are unavailable.",
                            "Les notifications Windows sont indisponibles."
                        )
                    }
                    .into(),
                );
                d.window.request_redraw();
            }
        }
        if let Some(at) = app.inbox.pending_at() {
            schedule(&mut self.next, at);
        }
        let open = std::mem::take(&mut app.inbox.open_mini);
        let hide = std::mem::take(&mut app.inbox.hide);
        let locked = app.accounts.is_some() || app.has_modal();
        if old != app.inbox.tray_available && !app.inbox.sleeping {
            d.window.request_redraw();
        }
        if d.hidden && !app.inbox.tray_available {
            d.restore();
        } else if hide && !locked {
            d.hide();
        }
        if locked || hide {
            self.dismiss();
        } else if open {
            self.mini(events, true);
        } else if let Some(popup) = &self.popup {
            popup.window.request_redraw();
        }
    }
    fn paint(&mut self, events: &ActiveEventLoop) {
        let Some(d) = &mut self.desktop else { return };
        self.next = None;
        if d.app.inbox.sleeping {
            self.next = d.background(events);
        } else {
            match d.paint(events) {
                Ok(next) => self.next = next,
                Err(e) => {
                    self.error = Some(e);
                    events.exit();
                    return;
                }
            }
        }
        self.service(events);
    }
}
impl ApplicationHandler<Wake> for Loop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.desktop.is_some() {
            return;
        }
        match Desktop::new(events, self.proxy.clone()) {
            Ok(d) => {
                self.desktop = Some(d);
                self.paint(events);
            }
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, event: Wake) {
        match event {
            Wake::Main(t) => schedule(&mut self.next, t),
            Wake::Popup(t) if self.popup.is_some() => schedule(&mut self.next_popup, t),
            Wake::Popup(_) => {}
            Wake::Shell(cmd) => self.command(events, cmd),
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(popup) = self.popup.as_mut().filter(|p| p.window.id() == id) {
            if popup.event(&event) {
                self.dismiss();
            } else if matches!(event, WindowEvent::RedrawRequested) {
                self.paint_popup();
            }
            return;
        }
        let Some(d) = self.desktop.as_mut().filter(|d| d.window.id() == id) else {
            return;
        };
        if matches!(event, WindowEvent::CloseRequested) {
            if d.app.prefs.alerts.keep_running
                && d.app.inbox.tray_available
                && d.app.accounts.is_none()
                && d.app.running.is_none()
                && !d.app.updates.modal()
            {
                d.hide();
                self.dismiss();
            } else {
                self.quit(events);
            }
            return;
        }
        let response = d.input.on_window_event(&d.window, &event);
        if matches!(event, WindowEvent::Resized(_)) && !d.hidden {
            if d.window.is_minimized() == Some(true) {
                if !d.app.inbox.sleeping {
                    d.sleep();
                }
            } else if d.app.inbox.sleeping {
                d.app.set_background(false);
                d.window.request_redraw();
            }
        }
        if d.app.inbox.sleeping {
            return;
        }
        if matches!(event, WindowEvent::RedrawRequested) {
            self.paint(events);
        } else if response.repaint
            || matches!(
                event,
                WindowEvent::Resized(_) | WindowEvent::Occluded(false)
            )
        {
            d.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        if gallery() {
            if self.next.is_none_or(|t| t <= now) {
                self.paint(events);
                self.next = Some(Instant::now() + Duration::from_millis(30));
            }
        } else {
            if self.next.is_some_and(|t| t <= now) {
                self.next = None;
                if let Some(d) = &self.desktop {
                    if d.app.inbox.sleeping {
                        self.paint(events);
                    } else {
                        d.window.request_redraw();
                    }
                }
            }
            if self.next_popup.is_some_and(|t| t <= now) {
                self.next_popup = None;
                if let Some(p) = &self.popup {
                    p.window.request_redraw();
                }
            }
        }
        let earliest = self.next.into_iter().chain(self.next_popup).min();
        events.set_control_flow(earliest.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
pub fn run() {
    #[cfg(feature = "qa")]
    crate::qa::mark("start");
    let result = (|| -> Result<()> {
        if shell::show_existing() {
            return Ok(());
        }
        let events = EventLoop::<Wake>::with_user_event().build()?;
        let mut app = Loop {
            desktop: None,
            popup: None,
            next_popup: None,
            last_double: None,
            proxy: events.create_proxy(),
            next: None,
            error: None,
        };
        events.run_app(&mut app)?;
        if let Some(e) = app.error {
            return Err(e);
        }
        Ok(())
    })();
    if let Err(e) = result {
        let error = windows::core::HSTRING::from(tr_format!(
            "Could not display GitLuneo.\n{e:#}",
            "Impossible d’afficher GitLuneo.\n{e:#}"
        ));
        // SAFETY: both UTF-16 strings live through the synchronous dialog.
        unsafe {
            MessageBoxW(None, &error, w!("GitLuneo"), MB_ICONERROR | MB_OK);
        }
    }
}
