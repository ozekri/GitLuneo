pub use egui::{self, *};
pub use egui_phosphor::regular as ic;
pub type C = Color32;
pub fn short(oid: &str) -> &str {
    oid.get(..7).unwrap_or(oid)
}
pub fn tint(c: C, base: C, alpha: f32) -> C {
    let f = |v: u8, b: u8| (v as f32 * alpha + b as f32 * (1. - alpha)).round() as u8;
    C::from_rgb(f(c.r(), base.r()), f(c.g(), base.g()), f(c.b(), base.b()))
}
pub fn palette(i: usize) -> C {
    const COLORS: [C; gitluneo::history::PALETTE_SIZE] = [
        ACCENT,
        C::from_rgb(166, 146, 254),
        BLUE,
        GOLD,
        C::from_rgb(246, 145, 183),
        C::from_rgb(149, 220, 123),
        C::from_rgb(244, 134, 119),
        C::from_rgb(111, 207, 231),
        C::from_rgb(145, 158, 255),
        C::from_rgb(190, 224, 120),
        C::from_rgb(84, 208, 213),
        C::from_rgb(255, 155, 108),
        C::from_rgb(236, 220, 111),
        C::from_rgb(215, 144, 255),
        RED,
        C::from_rgb(142, 194, 240),
    ];
    COLORS[i % COLORS.len()]
}
// Use a single accent for controls. Saturated hues identify data, not chrome.
pub const SIDE: C = C::from_rgb(14, 16, 19);
pub const BG: C = C::from_rgb(21, 23, 27);
pub const PANEL: C = C::from_rgb(29, 32, 37);
pub const RAISED: C = C::from_rgb(40, 44, 50);
pub const LINE: C = C::from_rgb(49, 53, 60);
pub const HAIRLINE: C = C::from_rgb(37, 41, 47);
pub const TEXT: C = C::from_rgb(240, 243, 246);
pub const MUTED: C = C::from_rgb(176, 182, 191);
pub const DIM: C = C::from_rgb(143, 151, 164);
pub const ACCENT: C = C::from_rgb(117, 230, 203);
pub const PRIMARY_DARK: C = C::from_rgb(30, 111, 95);
pub const TINT: C = C::from_rgb(31, 57, 55);
pub const MINT: C = C::from_rgb(116, 218, 164);
pub const BLUE: C = C::from_rgb(115, 182, 255);
pub const GOLD: C = C::from_rgb(244, 191, 113);
pub const RED: C = C::from_rgb(252, 127, 137);

#[cfg(windows)]
fn animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut enabled = 1_i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one Windows BOOL to pvParam.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::addr_of_mut!(enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled != 0
}

pub fn hover(res: &Response) -> f32 {
    if res.ctx.style().animation_time <= 0. {
        return if res.hovered() { 1. } else { 0. };
    }
    res.ctx.animate_bool_with_easing(
        res.id.with("hover"),
        res.hovered(),
        emath::easing::cubic_out,
    )
}

pub fn surface(ui: &Ui, res: &Response, area: Rect, selected: bool, base: C) {
    let light = hover(res);
    if selected || light > 0. {
        let color = if selected { TINT } else { base };
        fill(
            ui,
            area,
            7.,
            tint(RAISED, color, light * if selected { 0.25 } else { 0.76 }),
        );
    }
}

pub fn separator(ui: &Ui, a: Pos2, b: Pos2) {
    ui.painter().line_segment([a, b], (1., HAIRLINE));
}

pub fn underline(ui: &Ui, key: &str, start: f32, r: Rect) {
    let id = ui.id().with(key);
    let time = ui.style().animation_time;
    if time <= 0. {
        fill(
            ui,
            rect(r.left(), r.bottom() - 2., r.width(), 2.),
            1.,
            ACCENT,
        );
        return;
    }
    let x = start + ui.ctx().animate_value_with_time(id, r.left() - start, time);
    let w = ui
        .ctx()
        .animate_value_with_time(id.with("width"), r.width(), time);
    fill(ui, rect(x, r.bottom() - 2., w, 2.), 1., ACCENT);
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("strong".into()))
    } else {
        FontId::proportional(size)
    }
}
pub fn setup(ctx: &Context) {
    ctx.options_mut(|opt| opt.preload_font_glyphs = false);
    // Sampling the tiny atlas discs on D3D11 can bleed a one-pixel bar
    // above a node at 100% scaling. Tessellate the visible circles directly.
    ctx.tessellation_options_mut(|opt| opt.prerasterized_discs = false);
    let mut fonts = FontDefinitions::default();
    let mut strong = fonts.families[&FontFamily::Proportional].clone();
    if let Some(win) = std::env::var_os("WINDIR") {
        let path = std::path::PathBuf::from(win).join("Fonts");
        for (choices, key) in [
            (["Inter-Regular-slnt=0.ttf", "segoeui.ttf"], "text"),
            (["Inter-Bold-slnt=0.ttf", "seguisb.ttf"], "bold"),
            (["CascadiaMono.ttf", "consola.ttf"], "mono"),
        ] {
            if let Some(bytes) = choices
                .iter()
                .find_map(|file| std::fs::read(path.join(file)).ok())
            {
                fonts
                    .font_data
                    .insert(key.into(), FontData::from_owned(bytes).into());
                let family = match key {
                    "bold" => &mut strong,
                    "mono" => fonts.families.get_mut(&FontFamily::Monospace).unwrap(),
                    _ => fonts.families.get_mut(&FontFamily::Proportional).unwrap(),
                };
                family.insert(0, key.into());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("strong".into()), strong);
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    fonts
        .families
        .insert(FontFamily::Name("icon".into()), vec!["phosphor".into()]);
    ctx.set_fonts(fonts);
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1_f32, LINE);
    v.extreme_bg_color = SIDE;
    v.selection.bg_fill = C::from_rgb(42, 99, 91);
    v.selection.stroke.color = TEXT;
    v.window_corner_radius = CornerRadius::same(14);
    v.widgets.noninteractive.fg_stroke.color = DIM;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.hovered.weak_bg_fill = LINE;
    v.widgets.hovered.bg_stroke = Stroke::new(1_f32, DIM);
    v.widgets.active.weak_bg_fill = TINT;
    v.widgets.active.fg_stroke.color = ACCENT;
    v.override_text_color = Some(TEXT);
    v.widgets.active.bg_stroke = Stroke::new(1_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::ZERO;
        s.animation_time = 0.14;
        #[cfg(windows)]
        if !animations_enabled() {
            s.animation_time = 0.;
        }
        s.spacing.button_padding = vec2(12., 7.);
        s.spacing.scroll.bar_width = 5.;
        s.visuals.window_highlight_topmost = false;
        s.spacing.scroll.floating = true;
        s.interaction.tooltip_delay = 0.35;
    });
}
pub fn fill(ui: &Ui, r: Rect, radius: f32, c: C) {
    ui.painter().rect_filled(r, radius, c);
}
pub fn panel(ui: &Ui, r: Rect, radius: f32, c: C) {
    fill(ui, r, radius, c);
    ui.painter()
        .rect_stroke(r, radius, Stroke::new(1_f32, LINE), StrokeKind::Inside);
}
pub fn rule(ui: &Ui, a: Pos2, b: Pos2) {
    ui.painter().line_segment([a, b], (1., LINE));
}
pub fn icon(ui: &Ui, p: Pos2, id: &str, size: f32, c: C) {
    ui.painter().text(
        p,
        Align2::CENTER_CENTER,
        id,
        FontId::new(size, FontFamily::Name("icon".into())),
        c,
    );
}
pub fn txt(ui: &Ui, p: Pos2, s: &str, size: f32, c: C) {
    ui.painter()
        .text(p, Align2::LEFT_CENTER, s, font(size, false), c);
}
pub fn bold(ui: &Ui, p: Pos2, s: &str, size: f32, c: C) {
    ui.painter()
        .text(p, Align2::LEFT_CENTER, s, font(size, true), c);
}
pub fn center(ui: &Ui, p: Pos2, s: &str, size: f32, c: C) {
    ui.painter()
        .text(p, Align2::CENTER_CENTER, s, font(size, true), c);
}
pub fn clip(ui: &Ui, p: Pos2, width: f32, s: &str, size: f32, c: C, strong: bool) {
    if width <= 1. {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), font(size, strong), c);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(p - vec2(0., galley.size().y * 0.5), galley, c);
}
pub fn hit(ui: &Ui, r: Rect, id: impl std::hash::Hash) -> Response {
    ui.interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn button(ui: &Ui, r: Rect, id: &str, label: &str, ico: &str, primary: bool) -> bool {
    let res = hit(ui, r, id);
    let t = hover(&res);
    let fg = if primary {
        fill(ui, r, 8., tint(C::WHITE, ACCENT, 0.24 * t));
        SIDE
    } else {
        panel(ui, r, 8., tint(RAISED, PANEL, t));
        tint(TEXT, MUTED, 0.65 + 0.35 * t)
    };
    if label.is_empty() {
        icon(ui, r.center(), ico, 18., fg);
    } else if ico.is_empty() {
        center(ui, r.center(), label, 13.5, fg);
    } else {
        icon(ui, pos2(r.left() + 19., r.center().y), ico, 17., fg);
        center(ui, r.center() + vec2(11., 0.), label, 13.5, fg);
    }
    res.clicked()
}
pub fn tool(ui: &Ui, r: Rect, id: impl std::hash::Hash, ico: &str, help: &str, c: C) -> bool {
    let res = hit(ui, r, id).on_hover_text(help);
    let t = hover(&res);
    if t > 0. {
        fill(ui, r, 7., RAISED.gamma_multiply(t));
    }
    icon(ui, r.center(), ico, 18., tint(TEXT, c, t));
    res.clicked()
}
pub fn badge(ui: &Ui, p: Pos2, label: &str, c: C) {
    let gal = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(12.5, false), c);
    let w = gal.size().x + 18.;
    fill(ui, rect(p.x, p.y - 12., w, 24.), 6., tint(c, SIDE, 0.14));
    txt(ui, p + vec2(9., 0.), label, 12.5, c);
}
pub fn rows(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash,
    height: f32,
    n: usize,
    draw: impl FnMut(&mut Ui, usize, Rect),
) {
    scroll_rows(ui, r, id, height, n, None, draw);
}
pub fn scroll_rows(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash,
    height: f32,
    n: usize,
    offset: Option<f32>,
    mut draw: impl FnMut(&mut Ui, usize, Rect),
) {
    if r.height() < 2. || r.width() < 2. {
        return;
    }
    let mut inner = ui.new_child(UiBuilder::new().max_rect(r).id_salt(id));
    inner.set_clip_rect(r.intersect(ui.clip_rect()));
    let mut list = ScrollArea::vertical();
    if let Some(y) = offset {
        list = list.vertical_scroll_offset(y);
    }
    list.id_salt("list").auto_shrink([false, false]).show_rows(
        &mut inner,
        height,
        n,
        |ui, range| {
            for i in range {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                draw(ui, i, r);
            }
        },
    );
}
pub fn age(at: i64) -> String {
    if at == 0 {
        return "—".into();
    }
    let t = (gitluneo::model::now() - at).max(0);
    match t {
        0..60 => tr!("Just now", "À l’instant").into(),
        60..3600 => tr_format!("{} min ago", "Il y a {} min", t / 60),
        3600..86400 => tr_format!("{} h ago", "Il y a {} h", t / 3600),
        86400..172800 => tr!("Yesterday", "Hier").into(),
        172800..2592000 => tr_format!("{} d ago", "Il y a {} j", t / 86400),
        _ => chrono::DateTime::from_timestamp(at, 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format(tr!("%Y-%m-%d", "%d/%m/%Y"))
                    .to_string()
            })
            .unwrap_or_default(),
    }
}
pub fn language(s: &str) -> C {
    C::from_hex(s).unwrap_or(DIM)
}
pub fn empty(ui: &Ui, r: Rect, symbol: &str, title: &str, info: &str) {
    let p = r.center();
    icon(ui, p - vec2(0., 39.), symbol, 34., ACCENT);
    center(ui, p, title, 18., TEXT);
    center(ui, p + vec2(0., 30.), info, 14., MUTED);
}

pub fn branch_label(name: &str) -> &str {
    match name {
        "HEAD détachée" | "(detached HEAD)" => tr!("Detached HEAD", "HEAD détachée"),
        _ => name,
    }
}

// The language names never depend on the current locale. Use stable IDs and
// fixed widths so the two choices stay in place when the labels change.
pub fn language_switch(ui: &Ui, origin: Pos2, active: crate::Language) -> Option<crate::Language> {
    use crate::Language;
    let bounds = Rect::from_min_size(origin, vec2(164., 34.));
    panel(ui, bounds, 9., PANEL);
    let mut picked = None;
    for (i, (lang, name)) in [
        (Language::English, "English"),
        (Language::French, "Français"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = rect(origin.x + 3. + i as f32 * 79., origin.y + 3., 79., 28.);
        let res = hit(ui, r, ("display-language", i)).on_hover_cursor(CursorIcon::PointingHand);
        let selected = active == lang;
        if selected || res.hovered() {
            fill(ui, r, 6., if selected { TINT } else { RAISED });
        }
        center(
            ui,
            r.center(),
            name,
            13.,
            if selected {
                ACCENT
            } else if res.hovered() {
                TEXT
            } else {
                MUTED
            },
        );
        if res.clicked() && !selected {
            picked = Some(lang);
        }
    }
    picked
}
