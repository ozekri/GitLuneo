use super::*;

fn filter(ui: &mut Ui, r: Rect, query: &mut String, id: &str) -> Response {
    panel(ui, r, 7., PANEL);
    icon(
        ui,
        r.left_center() + vec2(16., 0.),
        ic::MAGNIFYING_GLASS,
        14.,
        DIM,
    );
    let cancel = !query.is_empty();
    let edit = ui.put(
        Rect::from_min_max(
            r.min + vec2(29., 5.),
            r.max - vec2(if cancel { 29. } else { 5. }, 4.),
        ),
        TextEdit::singleline(query)
            .id(Id::new(id))
            .frame(false)
            .font(font(13., false))
            .hint_text(tr!("Filter branches", "Filtrer les branches")),
    );
    if cancel
        && tool(
            ui,
            Rect::from_center_size(r.right_center() - vec2(14., 0.), Vec2::splat(22.)),
            ("clear", id),
            ic::X,
            tr!("Clear", "Effacer"),
            DIM,
        )
    {
        query.clear();
    }
    edit
}

fn matches(h: &History, query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    h.tips
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            query.is_empty()
                || t.label().to_lowercase().contains(&query)
                || t.oid.starts_with(&query)
        })
        .map(|(i, _)| i)
        .collect()
}

fn checkbox(ui: &Ui, p: Pos2, enabled: bool, mixed: bool, color: C) {
    let r = Rect::from_center_size(p, Vec2::splat(15.));
    if enabled || mixed {
        fill(ui, r, 4., color);
        icon(
            ui,
            p,
            if mixed { ic::MINUS } else { ic::CHECK },
            13.,
            if color == ACCENT { SIDE } else { MUTED },
        )
    } else {
        ui.painter()
            .rect_stroke(r, 4., Stroke::new(1.2_f32, LINE), StrokeKind::Inside);
    }
}

impl App {
    pub(super) fn branch_header(&mut self, ui: &mut Ui, r: Rect, repo: &Repo) -> bool {
        let x = r.left();
        let mid = r.top() + 17.;
        let current = self.current_branches.clone();
        let b = current.iter().find(|b| b.name == self.branch_name());
        let h = &self.explorer.data;
        let source = h
            .tips
            .iter()
            .zip(&h.enabled)
            .find(|(_, on)| **on)
            .map_or(Source::Pc, |(t, _)| t.source);
        if let Some(b) = b
            && self.tracked_available()
            && button(
                ui,
                rect(r.right() - 111., mid - 17., 111., 34.),
                "manage",
                "Actions",
                ic::DOTS_THREE,
                false,
            )
        {
            self.manage(repo, b);
            return true;
        }
        let label = source.label(self.branch_name());
        let max = (r.width() - 337.).max(105.);
        let width = ui
            .painter()
            .layout_no_wrap(label.clone(), font(16., true), TEXT)
            .size()
            .x
            .min(max);
        let field = rect(x, mid - 17., width + 65., 35.);
        let pick = hit(ui, field, "choose-tip").on_hover_text(tr!(
            "Switch branches in history",
            "Changer de branche dans l’historique"
        ));
        panel(ui, field, 7., if pick.hovered() { RAISED } else { PANEL });
        icon(
            ui,
            field.left_center() + vec2(17., 0.),
            glyph(source),
            18.,
            ACCENT,
        );
        clip(
            ui,
            field.left_center() + vec2(33., -1.),
            width + 1.,
            &label,
            16.,
            TEXT,
            true,
        );
        icon(
            ui,
            field.right_center() - vec2(16., 0.),
            ic::CARET_DOWN,
            15.,
            MUTED,
        );
        if matches!(source, Source::Past | Source::Tracking) {
            txt(
                ui,
                field.right_center() + vec2(14., 0.),
                source_text(source),
                13.,
                MUTED,
            );
        }
        if pick.clicked() {
            self.explorer.query.clear();
            self.explorer.branch_menu = true;
        }
        if self.explorer.branch_menu {
            let e = &mut self.explorer;
            let mut selected = None;
            let modal = actions::dialog("switch-ref").show(ui.ctx(), |ui| {
                ui.set_width(427.);
                let (top, _) = ui.allocate_exact_size(vec2(427., 42.), Sense::hover());
                bold(
                    ui,
                    top.left_center() - vec2(0., 6.),
                    tr!("Branch history", "Historique d’une branche"),
                    18.,
                    TEXT,
                );
                let close = tool(
                    ui,
                    Rect::from_center_size(top.right_center() - vec2(15., 6.), Vec2::splat(28.)),
                    "dismiss",
                    ic::X,
                    tr!("Close", "Fermer"),
                    MUTED,
                );
                let (field, _) = ui.allocate_exact_size(vec2(427., 33.), Sense::hover());
                let edit = filter(ui, field, &mut e.query, "pick-branch");
                if pick.clicked() {
                    edit.request_focus();
                }
                let visible = matches(&e.data, &e.query);
                if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    selected = visible.first().copied();
                }
                ui.add_space(10.);
                let (area, _) = ui.allocate_exact_size(
                    vec2(427., (e.data.tips.len().clamp(2, 8) * 40) as f32),
                    Sense::hover(),
                );
                rows(
                    ui,
                    area,
                    ("scope-tips", &e.query),
                    40.,
                    visible.len(),
                    |ui, i, row| {
                        let j = visible[i];
                        let tip = &e.data.tips[j];
                        let on = e.data.enabled[j];
                        let response = hit(ui, row, ("switch", j)).on_hover_text(tip.label());
                        if response.hovered() || on {
                            fill(ui, row, 7., if on { TINT } else { RAISED });
                        }
                        if response.clicked() {
                            selected = Some(j);
                        }
                        icon(
                            ui,
                            row.left_center() + vec2(17., 0.),
                            glyph(tip.source),
                            16.,
                            if on { ACCENT } else { DIM },
                        );
                        clip(
                            ui,
                            row.left_center() + vec2(35., 0.),
                            245.,
                            &tip.label(),
                            14.,
                            TEXT,
                            on,
                        );
                        clip(
                            ui,
                            row.right_center() - vec2(135., 0.),
                            101.,
                            source_text(tip.source),
                            12.,
                            MUTED,
                            false,
                        );
                        if on {
                            icon(
                                ui,
                                row.right_center() - vec2(19., 0.),
                                ic::CHECK,
                                16.,
                                ACCENT,
                            );
                        }
                    },
                );
                if visible.is_empty() {
                    center(
                        ui,
                        area.center(),
                        tr!("No matching branches", "Aucune branche trouvée"),
                        14.,
                        MUTED,
                    );
                }
                close
            });
            if modal.inner || modal.should_close() || selected.is_some() {
                e.branch_menu = false;
                e.query.clear();
            }
            if let Some(i) = selected {
                let tip = e.data.tips[i].clone();
                self.enter_history(repo, tip);
                return true;
            }
        }
        false
    }

    pub(super) fn tip_picker(&mut self, ui: &mut Ui, r: Rect, repo: &Repo) -> Option<usize> {
        rule(ui, r.right_top(), r.right_bottom());
        let x = r.left();
        let y = r.top();
        let w = r.width();
        let e = &mut self.explorer;
        let h = &mut e.data;
        let mut changed = false;
        let mut focus = None;
        let mut solo = None;
        let mut toggle = None;
        let mut hovered = None;
        let mut previous_trace = e.trace_tip;
        let field = rect(x + 7., y + 46., w - 22., 32.);
        let edit = filter(ui, field, &mut e.query, "graph-filter");
        let filtered = matches(h, &e.query);
        let narrowing = !e.query.trim().is_empty();
        let count = filtered.len();
        let n = filtered.iter().filter(|&&i| h.enabled[i]).count();
        let top = rect(x + 6., y + 5., w - 12., 37.);
        let all = hit(ui, top, "all-tips").on_hover_text(match (narrowing, n == count) {
            (true, true) => tr!("Hide matching branches", "Masquer les résultats du filtre"),
            (true, false) => tr!("Show matching branches", "Afficher les résultats du filtre"),
            (false, true) => tr!("Hide all", "Tout masquer"),
            (false, false) => tr!("Show all branches", "Afficher toutes les branches"),
        });
        if all.hovered() {
            fill(ui, top, 7., PANEL);
        }
        checkbox(
            ui,
            pos2(x + 21., top.center().y),
            n > 0 && n == count,
            n > 0 && n < count,
            ACCENT,
        );
        bold(
            ui,
            pos2(x + 38., top.center().y),
            if narrowing {
                tr!("Results", "Résultats")
            } else {
                "Branches"
            },
            14.5,
            TEXT,
        );
        ui.painter().text(
            top.right_center() - vec2(8., 0.),
            Align2::RIGHT_CENTER,
            format!("{n} / {count}"),
            font(12.5, true),
            MUTED,
        );
        if all.clicked() && count > 0 {
            for &i in &filtered {
                h.enabled[i] = n != count;
            }
            h.rebuild();
            changed = true;
        }
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            focus = filtered.first().copied();
        }
        let list = Rect::from_min_max(pos2(x + 5., y + 88.), r.max - vec2(5., 44.));
        if filtered.is_empty() {
            center(
                ui,
                list.center(),
                if h.tips.is_empty() {
                    tr!("No branches", "Aucune branche")
                } else {
                    tr!("No results", "Aucun résultat")
                },
                13.,
                MUTED,
            );
        }
        rows(
            ui,
            list,
            ("tips", &repo.key, &e.query),
            36.,
            filtered.len(),
            |ui, index, row| {
                let i = filtered[index];
                let t = &h.tips[i];
                let on = h.enabled[i];
                let col = if on { tip_color(h, i) } else { DIM };
                let p = row.left_center();
                let check = hit(
                    ui,
                    rect(row.left(), row.top(), 33., row.height()),
                    ("toggle", i),
                )
                .on_hover_text(if on {
                    tr!("Hide this branch", "Masquer cette branche")
                } else {
                    tr!("Show this branch", "Afficher cette branche")
                });
                let name = Rect::from_min_max(row.min + vec2(33., 0.), row.max - vec2(31., 0.));
                let select = hit(ui, name, ("jump", i)).on_hover_text(tr_format!(
                    "{}   {}\n{}   Jump to commit\nCtrl + click to isolate this branch",
                    "{}   {}\n{}   Aller au commit\nCtrl + clic pour isoler cette branche",
                    t.label(),
                    source_text(t.source),
                    short(&t.oid)
                ));
                let over = ui.rect_contains_pointer(row);
                let active = e.trace_tip == Some(i);
                let head = t.source == Source::Pc
                    && repo
                        .copies
                        .get(self.copy)
                        .is_some_and(|l| l.branch == t.name);
                let default = t.online()
                    && repo
                        .remote
                        .as_ref()
                        .is_some_and(|g| g.default_branch == t.name);
                if active || over {
                    fill(
                        ui,
                        row.shrink2(vec2(0., 1.)),
                        7.,
                        if active { tint(col, BG, 0.12) } else { RAISED },
                    );
                }
                if select.hovered() && on {
                    hovered = Some(i);
                }
                if check.clicked() {
                    toggle = Some(i);
                } else if select.clicked() {
                    if ui.input(|i| i.modifiers.command) {
                        solo = Some(i)
                    } else {
                        focus = Some(i)
                    }
                }
                checkbox(ui, p + vec2(16., 0.), on, false, RAISED);
                icon(ui, p + vec2(40., 0.), glyph(t.source), 15., col);
                let marker = if head {
                    "HEAD"
                } else if t.source == Source::Tracking {
                    "Fetch"
                } else if default {
                    tr!("Default", "Défaut")
                } else {
                    ""
                };
                let show_marker = !marker.is_empty() && !over;
                let reserve = if show_marker {
                    55.
                } else if over {
                    32.
                } else {
                    9.
                };
                clip(
                    ui,
                    p + vec2(54., -0.5),
                    row.width() - 54. - reserve,
                    &t.label(),
                    13.2,
                    if active {
                        col
                    } else if !on {
                        DIM
                    } else if t.source == Source::Pc || head {
                        TEXT
                    } else {
                        MUTED
                    },
                    head || active,
                );
                if show_marker {
                    let tag = rect(row.right() - 51., p.y - 9., 44., 18.);
                    ui.painter().text(
                        tag.center(),
                        Align2::CENTER_CENTER,
                        marker,
                        font(11., false),
                        DIM,
                    );
                }
                if over
                    && tool(
                        ui,
                        Rect::from_center_size(
                            row.right_center() - vec2(16., 0.),
                            Vec2::splat(27.),
                        ),
                        ("only", i),
                        ic::CROSSHAIR_SIMPLE,
                        tr!("Show only this branch", "Afficher uniquement cette branche"),
                        MUTED,
                    )
                {
                    solo = Some(i);
                }
            },
        );
        if let Some(i) = toggle {
            h.toggle(i);
            changed = true;
        }
        if let Some(i) = solo {
            h.select(Some(i));
            changed = true;
        }
        if changed {
            previous_trace = None;
            e.jump_to = None;
            e.highlight = None;
        }
        if let Some(i) = focus {
            if !h.enabled[i] {
                h.toggle(i);
                changed = true;
            }
            if previous_trace == Some(i) {
                previous_trace = None;
                e.highlight = None;
                e.jump_to = None;
            } else {
                previous_trace = Some(i);
                e.jump_to = Some(h.tips[i].oid.clone());
            }
        }
        e.trace_tip = previous_trace;
        let foot = rect(x + 9., r.bottom() - 38., w - 18., 33.);
        rule(ui, foot.left_top(), foot.right_top());
        if let Some(i) = e.trace_tip {
            let clear = hit(ui, foot, "clear-trace")
                .on_hover_text(tr!("Stop tracking   Esc", "Quitter le suivi   Échap"));
            icon(
                ui,
                foot.left_center() + vec2(11., 0.),
                glyph(h.tips[i].source),
                15.,
                tip_color(h, i),
            );
            clip(
                ui,
                foot.left_center() + vec2(24., 0.),
                foot.width() - 50.,
                &h.tips[i].label(),
                12.5,
                tip_color(h, i),
                true,
            );
            icon(ui, foot.right_center() - vec2(11., 0.), ic::X, 14., MUTED);
            if clear.clicked() {
                e.trace_tip = None;
                e.highlight = None;
                e.jump_to = None;
            }
        } else {
            icon(
                ui,
                foot.left_center() + vec2(11., 0.),
                ic::CURSOR_CLICK,
                14.,
                DIM,
            );
            clip(
                ui,
                foot.left_center() + vec2(24., 0.),
                foot.width() - 24.,
                tr!("Click a name to track", "Clic sur le nom pour suivre"),
                12.,
                MUTED,
                false,
            );
        }
        if changed {
            let missing = h
                .tips
                .iter()
                .enumerate()
                .any(|(i, t)| h.enabled[i] && !h.loaded(&t.oid));
            if !missing {
                e.problem = None;
            }
            if e.loading {
                e.revision += 1;
                if h.active() == 0 {
                    self.stop_history();
                } else {
                    e.pending = missing;
                }
            } else {
                self.fetch_history(repo, false);
            }
        }
        hovered
    }
}
