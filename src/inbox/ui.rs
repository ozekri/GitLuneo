use super::*;

pub(crate) enum Mini {
    Close,
    Open,
    Settings,
    Go(u64),
}

const ROW: f32 = 61.;

impl App {
    pub(crate) fn mini(&mut self, ctx: &Context, logo: TextureId) -> Option<Mini> {
        let mut action = None;
        let mut visible = Vec::new();
        let unread = self.inbox.unread();
        ctx.request_repaint_after(Duration::from_secs(30));
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return Some(Mini::Close);
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let x = r.left();
                let w = r.width();
                let right = r.right();
                let top = r.top();
                let header = rect(x, top, w, 57.);
                fill(ui, header, 0., SIDE);
                ui.painter().image(
                    logo,
                    rect(x + 15., top + 13., 31., 31.),
                    rect(0., 0., 1., 1.),
                    C::WHITE,
                );
                bold(ui, pos2(x + 52., top + 28.), "GitLuneo", 18., TEXT);
                let tool_rect = |i: f32| rect(right - 43. - i * 36., top + 12., 32., 32.);
                if tool(
                    ui,
                    tool_rect(2.),
                    "refresh",
                    ic::ARROW_CLOCKWISE,
                    tr!("Sync", "Synchroniser"),
                    MUTED,
                ) {
                    self.sync();
                    self.refresh_local();
                }
                if tool(
                    ui,
                    tool_rect(1.),
                    "options",
                    ic::GEAR_SIX,
                    "Notifications",
                    MUTED,
                ) {
                    action = Some(Mini::Settings);
                }
                if tool(
                    ui,
                    tool_rect(0.),
                    "close",
                    ic::X,
                    tr!("Dismiss", "Fermer"),
                    MUTED,
                ) {
                    action = Some(Mini::Close);
                }
                separator(ui, header.left_bottom(), header.right_bottom());
                let y = top + 83.;
                bold(
                    ui,
                    pos2(x + 19., y),
                    tr!("Recent activity", "Activité récente"),
                    16.,
                    TEXT,
                );
                if unread > 0 {
                    badge(ui, pos2(x + 157., y), &unread.to_string(), GOLD);
                    let b = rect(right - 148., y - 15., 134., 30.);
                    let read = hit(ui, b, "read")
                        .on_hover_text(tr!("Mark all as read", "Tout marquer comme lu"));
                    let c = if read.hovered() { TEXT } else { ACCENT };
                    let label = tr!("Mark all read", "Tout lire");
                    let len = ui
                        .painter()
                        .layout_no_wrap(label.into(), font(12.8, false), c)
                        .size()
                        .x;
                    icon(ui, pos2(b.right() - len - 20., y), ic::CHECKS, 16., c);
                    txt(ui, pos2(b.right() - len - 5., y), label, 12.8, c);
                    if read.clicked() {
                        self.inbox.mark_read();
                    }
                } else if self.prefs.alerts.favorites_only {
                    ui.painter().text(
                        pos2(right - 19., y),
                        Align2::RIGHT_CENTER,
                        tr!("Favorites", "Favoris"),
                        font(13., false),
                        GOLD,
                    );
                }
                let area = Rect::from_min_max(
                    pos2(x + 8., top + 108.),
                    pos2(right - 8., r.bottom() - 68.),
                );
                let entries: Vec<_> = self
                    .inbox
                    .entries
                    .iter()
                    .filter(|e| e.enabled(&self.prefs))
                    .collect();
                if entries.is_empty() {
                    let p = area.center();
                    ui.painter().circle_filled(p - vec2(0., 35.), 27., TINT);
                    icon(ui, p - vec2(0., 35.), ic::MOON_STARS, 27., ACCENT);
                    center(
                        ui,
                        p + vec2(0., 12.),
                        tr!("Nothing new yet", "Rien de nouveau"),
                        16.,
                        TEXT,
                    );
                    let subtitle =
                        if self.prefs.alerts.favorites_only && self.prefs.stars.is_empty() {
                            tr!(
                                "Star a repository or turn off Favorites only.",
                                "Ajoute un favori ou désactive le filtre Favoris."
                            )
                        } else {
                            tr!(
                                "Selected events will appear here.",
                                "Les événements choisis apparaîtront ici."
                            )
                        };
                    ui.painter().text(
                        p + vec2(0., 40.),
                        Align2::CENTER_CENTER,
                        subtitle,
                        font(13., false),
                        MUTED,
                    );
                } else {
                    let id = Id::new("cursor");
                    let mut selected = ui.data_mut(|d| d.get_temp::<u64>(id));
                    let mut offset = None;
                    if let Some(key) = ctx.input(|i| {
                        [Key::ArrowDown, Key::ArrowUp, Key::Enter]
                            .into_iter()
                            .find(|&k| i.key_pressed(k))
                    }) {
                        let current = entries.iter().position(|e| Some(e.id) == selected);
                        let pos = match key {
                            Key::ArrowUp => current.unwrap_or(0).saturating_sub(1),
                            Key::ArrowDown => current.map_or(0, |i| (i + 1).min(entries.len() - 1)),
                            _ => current.unwrap_or(0),
                        };
                        let entry = &entries[pos];
                        if key == Key::Enter {
                            action = Some(Mini::Go(entry.id));
                        } else {
                            selected = Some(entry.id);
                            ui.data_mut(|d| d.insert_temp(id, entry.id));
                            offset = Some((pos as f32 * ROW - (area.height() - ROW) * 0.5).max(0.));
                        }
                    }
                    scroll_rows(
                        ui,
                        area,
                        "items",
                        ROW,
                        entries.len(),
                        offset,
                        |ui, i, row| {
                            let entry = &entries[i];
                            if row.intersects(area) {
                                visible.push(entry.id);
                            }
                            let (glyph, color, label) = entry.label();
                            let b = row.shrink2(vec2(1., 1.5));
                            let response = hit(ui, b, ("item", entry.id)).on_hover_text(format!(
                                "{}\n{}",
                                entry.project,
                                entry.subtitle()
                            ));
                            let active = Some(entry.id) == selected || response.has_focus();
                            let y = b.center().y;
                            let highlight = if response.hovered() || active {
                                RAISED
                            } else if entry.unread {
                                tint(ACCENT, BG, 0.048)
                            } else {
                                BG
                            };
                            fill(ui, b, 8., highlight);
                            if response.clicked() {
                                action = Some(Mini::Go(entry.id));
                            }
                            if entry.unread {
                                fill(ui, rect(b.left(), y - 12., 2., 24.), 1., ACCENT);
                            }
                            let emblem = b.left_center() + vec2(27., 0.);
                            fill(
                                ui,
                                Rect::from_center_size(emblem, Vec2::splat(33.)),
                                9.,
                                tint(color, BG, 0.11),
                            );
                            icon(ui, emblem, glyph, 18., color);
                            let left = b.left() + 54.;
                            let end = b.right() - 12.;
                            clip(
                                ui,
                                pos2(left, y - 10.),
                                end - left - 103.,
                                &entry.project,
                                14.2,
                                TEXT,
                                true,
                            );
                            ui.painter().text(
                                pos2(end, y - 10.),
                                Align2::RIGHT_CENTER,
                                age(entry.at),
                                font(12., false),
                                DIM,
                            );
                            let counts =
                                entry.lines.filter(|s| matches!(s, LineStats::Known { .. }));
                            let subtitle = match &entry.kind {
                                Kind::Remote(what)
                                    if matches!(
                                        what.as_str(),
                                        "branch_updated" | "update" | "Branche mise à jour"
                                    ) =>
                                {
                                    format!("GitHub   {}", entry.detail)
                                }
                                Kind::Local(_) => format!("Local   {}", entry.detail),
                                _ if entry.detail.is_empty() => label.to_owned(),
                                _ => entry.subtitle(),
                            };
                            clip(
                                ui,
                                pos2(left, y + 11.),
                                end - left - if counts.is_some() { 101. } else { 0. },
                                &subtitle,
                                12.7,
                                MUTED,
                                false,
                            );
                            if let Some(stats) = counts {
                                timeline::line_counts(ui, pos2(end - 43., y + 11.), stats, true);
                            }
                        },
                    );
                }
                let foot = rect(x, r.bottom() - 61., w, 61.);
                fill(ui, foot, 0., SIDE);
                separator(ui, foot.left_top(), foot.right_top());
                let cy = foot.center().y;
                let (symbol, color, status) = if self.busy || self.scanning {
                    (
                        ic::ARROW_CLOCKWISE,
                        ACCENT,
                        tr!("Syncing…", "Synchronisation…"),
                    )
                } else if self.prefs.offline {
                    if self.snap.login.is_empty() {
                        (ic::FOLDER, ACCENT, tr!("Local mode", "Mode local"))
                    } else {
                        (ic::PAUSE, GOLD, tr!("GitHub paused", "GitHub en pause"))
                    }
                } else if !self.warning.is_empty() {
                    (
                        ic::WARNING_CIRCLE,
                        GOLD,
                        tr!("Check settings", "Voir les réglages"),
                    )
                } else {
                    (ic::CLOUD_CHECK, ACCENT, tr!("Connected", "Connecté"))
                };
                icon(ui, pos2(x + 26., cy), symbol, 18., color);
                clip(ui, pos2(x + 43., cy), w - 232., status, 13., MUTED, false);
                if button(
                    ui,
                    rect(right - 176., cy - 17., 161., 34.),
                    "open",
                    tr!("Open GitLuneo", "Ouvrir GitLuneo"),
                    ic::ARROW_UP_RIGHT,
                    true,
                ) {
                    action = Some(Mini::Open);
                }
            });
        self.preview_rows(&visible);
        action
    }
}
