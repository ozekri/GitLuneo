//! Windows renderer. Keep the device and the UI on the event-loop thread.
//! Workers wake the loop by posting a deadline; an idle window never polls.
use super::{App, moon};
use anyhow::{Context, Result, bail};
use std::time::Instant;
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
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Icon, Theme, Window, WindowId},
};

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
    display: Display,
    bootstrap: Option<Bootstrap>,
    input: egui_winit::State,
    app: App,
    ctx: egui::Context,
    shown: bool,
    window: Window,
}
impl Desktop {
    fn new(events: &ActiveEventLoop, proxy: EventLoopProxy<Instant>) -> Result<Self> {
        // Font loading, the SQLite snapshot and device creation are independent.
        let ctx = egui::Context::default();
        ctx.set_request_repaint_callback(move |request| {
            if let Some(t) = Instant::now().checked_add(request.delay) {
                let _ = proxy.send_event(t);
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
        Ok(Self {
            display,
            input,
            app,
            ctx,
            window,
            shown: false,
            bootstrap,
        })
    }
    fn paint(&mut self, events: &ActiveEventLoop) -> Result<Option<Instant>> {
        let win = &self.window;
        if win.inner_size().width == 0 || win.inner_size().height == 0 {
            return Ok(None);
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
        if let Some(first) = &mut self.bootstrap {
            let (display, done) = first.poll(win, &mut graphics.textures_delta);
            if let Some(gpu) = display {
                self.display = gpu;
            }
            if done {
                self.bootstrap = None;
            }
        }
        self.input.handle_platform_output(win, platform);
        self.display.render(win, &self.ctx, graphics)?;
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
                        let image = self.display.read_pixels()?;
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
            self.display.swap.Present(1, DXGI_PRESENT(0)).ok()?;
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
    desktop: Option<Desktop>,
    proxy: EventLoopProxy<Instant>,
    next: Option<Instant>,
    error: Option<anyhow::Error>,
}
impl Loop {
    fn wake_at(&mut self, t: Instant) {
        self.next = Some(self.next.map_or(t, |n| n.min(t)));
    }
}
impl ApplicationHandler<Instant> for Loop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.desktop.is_some() {
            return;
        }
        match Desktop::new(events, self.proxy.clone()).and_then(|mut d| {
            d.paint(events)?;
            Ok(d)
        }) {
            Ok(d) => self.desktop = Some(d),
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, t: Instant) {
        self.wake_at(t);
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(d) = self.desktop.as_mut().filter(|d| d.window.id() == id) else {
            return;
        };
        if matches!(event, WindowEvent::CloseRequested) {
            if let Some(flow) = d.app.accounts.as_ref().and_then(|a| a.flow.as_ref()) {
                flow.cancel();
            }
            if d.app.running.is_some() {
                d.app.confirm_exit = true;
                d.window.request_redraw();
            } else {
                events.exit();
            }
            return;
        }
        let response = d.input.on_window_event(&d.window, &event);
        if matches!(event, WindowEvent::RedrawRequested) {
            self.next = None;
            match d.paint(events) {
                Ok(next) => self.next = next,
                Err(e) => {
                    self.error = Some(e);
                    events.exit();
                }
            }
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
        // Hidden QA windows do not receive WM_PAINT on Windows.
        #[cfg(feature = "qa")]
        if std::env::var_os("GITLUNEO_QA").is_some()
            && let Some(d) = &mut self.desktop
        {
            let now = Instant::now();
            let at = self
                .next
                .unwrap_or(now)
                .min(now + std::time::Duration::from_millis(40));
            if at <= now {
                if let Err(e) = d.paint(events) {
                    self.error = Some(e);
                    events.exit();
                    return;
                }
                self.next = Some(Instant::now() + std::time::Duration::from_millis(30));
            } else {
                self.next = Some(at);
            }
            events.set_control_flow(ControlFlow::WaitUntil(self.next.unwrap_or(now)));
            return;
        }
        let flow = match self.next {
            Some(t) if t <= Instant::now() => {
                self.next = None;
                if let Some(d) = &self.desktop {
                    d.window.request_redraw();
                }
                ControlFlow::Wait
            }
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        };
        events.set_control_flow(flow);
    }
}
pub fn run() {
    #[cfg(feature = "qa")]
    crate::qa::mark("start");
    let result = (|| -> Result<()> {
        let events = EventLoop::<Instant>::with_user_event().build()?;
        let mut app = Loop {
            desktop: None,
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
