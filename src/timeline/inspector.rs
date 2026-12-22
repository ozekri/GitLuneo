use super::*;

impl App {
    pub fn inspect_commit(&mut self, ctx: &Context) {
        let Some(id) = self.explorer.inspector.clone() else {
            return;
        };
        let Some(c) = self.explorer.data.commits.get(&id) else {
            self.explorer.inspector = None;
            return;
        };
        let mut visible = Vec::new();
        let mut target = None;
        let mut open = None;
        let h = &self.explorer.data;
        let index = h.row_index(&id);
        let modal = actions::dialog("inspect").show(ctx, |ui| {
            ui.set_width(487.);
            ui.spacing_mut().item_spacing = vec2(10., 12.);
            let (top, _) = ui.allocate_exact_size(vec2(487., 30.), Sense::hover());
            icon(
                ui,
                top.left_center() + vec2(10., 0.),
                ic::GIT_COMMIT,
                20.,
                ACCENT,
            );
            bold(
                ui,
                top.left_center() + vec2(33., 0.),
                if c.parents.len() > 1 {
                    tr!("Merge commit", "Commit de fusion")
                } else {
                    "Commit"
                },
                18.,
                TEXT,
            );
            let close = tool(
                ui,
                Rect::from_center_size(top.right_center() - vec2(15., 0.), Vec2::splat(29.)),
                "dismiss-commit",
                ic::X,
                tr!("Close", "Fermer"),
                MUTED,
            );
            ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                ui.set_width(475.);
                ui.label(RichText::new(&c.title).font(font(19., true)));
                let when = chrono::DateTime::from_timestamp(c.at, 0)
                    .map(|d| {
                        d.with_timezone(&chrono::Local)
                            .format(tr!("%Y-%m-%d at %H:%M", "%d/%m/%Y à %H:%M"))
                            .to_string()
                    })
                    .unwrap_or_default();
                ui.label(RichText::new(format!("{}   {when}", c.author)).color(MUTED));
                if let LineStats::Known { added, removed } = c.lines {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr!("Lines added", "Lignes ajoutées"));
                        ui.label(RichText::new(format!("+{added}")).monospace().color(MINT));
                        ui.label(tr!("Removed", "Supprimées"));
                        ui.label(RichText::new(format!("−{removed}")).monospace().color(RED));
                    });
                } else {
                    ui.label(RichText::new(lines::description(c.lines)).color(DIM));
                }
                ui.label(RichText::new(&id).monospace().color(ACCENT));
                let labels = index.map_or(&[][..], |i| h.rows[i].labels.as_slice());
                let graph = self.page == Page::Graph;
                if !labels.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6., 6.);
                        for &j in labels {
                            if reference(ui, h, j, graph) {
                                open = Some(j);
                            }
                        }
                    });
                }
                let mut descendants = index.map(|i| h.containing_tips(i)).unwrap_or_default();
                descendants.retain(|&j| h.tips[j].oid != id);
                if graph && !descendants.is_empty() {
                    let count = descendants.len();
                    let title = match (labels.is_empty(), count) {
                        (true, 1) => tr!("In 1 branch", "Présent dans 1 branche").to_owned(),
                        (true, n) => tr_format!("In {n} branches", "Présent dans {n} branches"),
                        (false, 1) => {
                            tr!("In 1 other branch", "Présent dans 1 autre branche").to_owned()
                        }
                        (false, n) => {
                            tr_format!("In {n} other branches", "Présent dans {n} autres branches")
                        }
                    };
                    ui.collapsing(title, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6., 6.);
                            for &j in &descendants {
                                if reference(ui, h, j, true) {
                                    open = Some(j);
                                }
                            }
                        });
                    });
                }
                let children = index
                    .into_iter()
                    .flat_map(|i| h.rows[i].children.iter())
                    .map(|&j| h.rows[j].id.clone())
                    .collect::<Vec<_>>();
                for (title, ids) in [
                    (
                        if c.parents.len() > 1 {
                            tr!("Merge parents", "Parents de la fusion")
                        } else {
                            "Parent"
                        },
                        &c.parents,
                    ),
                    (
                        if children.len() > 1 {
                            tr!("Child commits", "Commits enfants")
                        } else {
                            tr!("Child commit", "Commit enfant")
                        },
                        &children,
                    ),
                ] {
                    if ids.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(title).color(MUTED));
                    for oid in ids {
                        let j = h.row_index(oid);
                        let color = j.map_or(DIM, |i| palette(h.rows[i].marker()));
                        let name = h.commits.get(oid).map_or(
                            tr!("Outside loaded history", "Hors de l’historique chargé"),
                            |c| c.title.as_str(),
                        );
                        let (row, response) =
                            ui.allocate_exact_size(vec2(465., 29.), Sense::click());
                        let over = response.hovered() && j.is_some();
                        fill(ui, row, 6., if over { RAISED } else { PANEL });
                        icon(
                            ui,
                            row.left_center() + vec2(15., 0.),
                            ic::GIT_COMMIT,
                            16.,
                            color,
                        );
                        ui.painter().text(
                            row.left_center() + vec2(33., 0.),
                            Align2::LEFT_CENTER,
                            short(oid),
                            FontId::monospace(12.5),
                            color,
                        );
                        clip(
                            ui,
                            row.left_center() + vec2(103., 0.),
                            if j.is_some() {
                                330. - lines::WIDTH
                            } else {
                                330.
                            },
                            name,
                            13.,
                            if j.is_some() { TEXT } else { DIM },
                            false,
                        );
                        if let Some(relative) = h.commits.get(oid).filter(|_| j.is_some()) {
                            if ui.is_rect_visible(row) {
                                visible.push(relative);
                                lines::paint(
                                    ui,
                                    row.right_center() - vec2(80., 0.),
                                    relative.lines,
                                    true,
                                );
                            }
                            icon(
                                ui,
                                row.right_center() - vec2(16., 0.),
                                ic::ARROW_RIGHT,
                                14.,
                                MUTED,
                            );
                            if response
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(format!(
                                    "{name}\n{}\n{oid}",
                                    lines::description(relative.lines)
                                ))
                                .clicked()
                            {
                                target = Some(oid.clone());
                            }
                        }
                    }
                }
            });
            let (b, _) = ui.allocate_exact_size(vec2(487., 37.), Sense::hover());
            if button(
                ui,
                rect(b.left(), b.top(), 176., 37.),
                "copyid",
                tr!("Copy SHA", "Copier le SHA"),
                ic::COPY,
                true,
            ) {
                ctx.copy_text(id.clone());
                return true;
            }
            if let Some(remote) = self.current().and_then(|r| r.remote.as_ref())
                && self.explorer.data.known_on_github(&id)
                && button(
                    ui,
                    rect(b.left() + 188., b.top(), 193., 37.),
                    "ghcommit",
                    tr!("View on GitHub", "Voir sur GitHub"),
                    ic::ARROW_SQUARE_OUT,
                    false,
                )
            {
                self.open(format!("https://github.com/{}/commit/{id}", remote.full));
            }
            close
        });
        if let Some(repo) = self.current().cloned()
            && let Some(copy) = repo.copies.get(self.copy)
        {
            lines::Worker::request(
                &mut self.explorer.lines,
                ctx,
                &copy.path,
                std::iter::once(c).chain(visible),
            );
        }
        if let Some(j) = open
            && let Some(repo) = self.current().cloned()
        {
            let tip = h.tips[j].clone();
            self.explorer.inspector = None;
            self.remember_graph();
            self.enter_history(&repo, tip);
            self.explorer.jump_to = Some(id);
            return;
        }
        if let Some(id) = target {
            self.explorer.jump_to = Some(id);
            self.explorer.trace_tip = None;
            self.explorer.inspector = None;
        }
        if modal.inner || modal.should_close() {
            self.explorer.inspector = None;
        }
    }
}

fn reference(ui: &mut Ui, h: &History, j: usize, graph: bool) -> bool {
    let tip = &h.tips[j];
    let label = tip.label();
    let color = tip_color(h, j);
    let width = ui
        .painter()
        .layout_no_wrap(label.clone(), font(13., false), color)
        .size()
        .x;
    let (_, b) = ui.allocate_space(vec2((width + 35.).min(440.), 25.));
    // Keep the click target stable when line counts arrive above the refs.
    let response = ui.interact(
        b,
        Id::new(("inspect-ref", j)),
        if graph {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let over = graph && response.hovered();
    fill(ui, b, 5., tint(color, SIDE, if over { 0.3 } else { 0.15 }));
    icon(
        ui,
        b.left_center() + vec2(13., 0.),
        glyph(tip.source),
        15.,
        color,
    );
    clip(
        ui,
        b.left_center() + vec2(24., 0.),
        b.width() - 28.,
        &label,
        13.,
        color,
        false,
    );
    let description = format!("{label}   {}", source_text(tip.source));
    if graph {
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tr_format!(
                "{description}\nView this commit in the branch history",
                "{description}\nVoir ce commit dans l’historique de la branche"
            ))
            .clicked()
    } else {
        response.on_hover_text(description);
        false
    }
}
