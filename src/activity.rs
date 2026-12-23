use super::*;

impl App {
    pub fn activity(&mut self, ui: &mut Ui, r: Rect) {
        let x = r.left();
        let y = r.top();
        let w = r.width();
        bold(ui, pos2(x, y + 18.), tr!("Activity", "Activité"), 31., TEXT);
        let mut left = x;
        for (scope, label, width) in [
            (Scope::All, tr!("All", "Tout"), 65.),
            (Scope::Branches, "Branches", 104.),
            (Scope::Cloud, "GitHub", 88.),
            (Scope::Local, tr!("This PC", "Ce PC"), 76.),
        ] {
            let area = rect(left, y + 45., width, 32.);
            let res = hit(ui, area, ("feed", label));
            if res.clicked() {
                self.feed = scope;
            }
            let on = self.feed == scope;
            if on {
                underline(ui, "activity", x, area.shrink2(vec2(7., -7.)));
                center(ui, area.center(), label, 13.5, TEXT);
            } else {
                ui.painter().text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font(14., false),
                    tint(TEXT, MUTED, hover(&res)),
                );
            }
            left += width + 2.;
        }
        let mut items = Vec::new();
        if self.feed != Scope::Local {
            for c in &self.snap.changes {
                if self.feed == Scope::Branches && c.branch.is_empty() {
                    continue;
                }
                let (glyph, color, note) = activity_label(&c.what);
                items.push(FeedEvent {
                    at: c.at,
                    full: &c.full,
                    note,
                    glyph,
                    color,
                    branch: &c.branch,
                    tip: c.tip.as_deref(),
                    local: None,
                    viewed: Some(inbox::Viewed::Change(c)),
                });
            }
        }
        for r in &self.repos {
            if matches!(self.feed, Scope::All | Scope::Cloud)
                && let Some(g) = r.remote.as_ref().filter(|g| g.pushed > 0)
            {
                items.push(FeedEvent {
                    at: g.pushed,
                    full: &g.full,
                    note: tr!("Latest push on GitHub", "Dernier push sur GitHub"),
                    glyph: ic::CLOUD_ARROW_UP,
                    color: BLUE,
                    branch: "",
                    tip: None,
                    local: None,
                    viewed: None,
                });
            }
            if matches!(self.feed, Scope::All | Scope::Local) {
                for (i, l) in r.copies.iter().enumerate().filter(|(_, l)| l.updated > 0) {
                    let branch = if l.newest_branch.is_empty() {
                        &l.branch
                    } else {
                        &l.newest_branch
                    };
                    let tip = l.heads.get(branch).map(String::as_str);
                    items.push(FeedEvent {
                        at: l.updated,
                        full: r.full(),
                        note: tr!("Latest local commit", "Dernier commit local"),
                        glyph: ic::GIT_COMMIT,
                        color: MINT,
                        branch,
                        tip,
                        local: Some((&r.key, i)),
                        viewed: tip.map(|id| inbox::Viewed::Local(&l.path, branch, id)),
                    });
                }
            }
        }
        items.sort_by_key(|row| std::cmp::Reverse(row.at));
        let list = rect(x, y + 84., w, r.height() - 84.);
        rule(ui, list.left_top(), list.right_top());
        if items.is_empty() {
            empty(
                ui,
                list,
                ic::PULSE,
                tr!("No activity", "Aucune activité"),
                tr!(
                    "Changes will appear here as GitLuneo detects them.",
                    "Les changements détectés apparaîtront ici."
                ),
            );
            return;
        }
        let mut selected = None;
        rows(
            ui,
            list.shrink(6.),
            ("events", self.feed),
            72.,
            items.len(),
            |ui, i, row| {
                let e = &items[i];
                let label = if e.local.is_some() || e.branch.is_empty() {
                    branch_label(e.branch).to_owned()
                } else {
                    let repo = self
                        .repos
                        .iter()
                        .find(|r| r.full().eq_ignore_ascii_case(e.full));
                    let fetched = repo
                        .and_then(|r| r.copies.first())
                        .and_then(|l| l.tracking.get(e.branch));
                    let server = repo
                        .and_then(|r| r.remote.as_ref())
                        .and_then(|r| r.heads.get(e.branch));
                    server
                        .map_or(gitluneo::history::Source::Past, |oid| {
                            gitluneo::history::Source::server(fetched, oid)
                        })
                        .label(e.branch)
                };
                let cy = row.center().y;
                let response = hit(ui, row, ("event", i)).on_hover_text(if e.branch.is_empty() {
                    tr_format!("History of {}", "Historique de {}", e.full)
                } else {
                    format!(
                        "{}  /  {}\n{}",
                        e.full,
                        label,
                        e.tip.unwrap_or(tr!("View commits", "Afficher les commits"))
                    )
                });
                surface(ui, &response, row, false, BG);
                if let Some(viewed) = e.viewed {
                    self.inbox.observe(ui, row, viewed, response.clicked());
                }
                if response.clicked() {
                    selected = Some(i);
                }
                let p = pos2(x + 26., cy);
                let line = Stroke::new(1.3_f32, LINE);
                if i > 0 {
                    ui.painter()
                        .line_segment([pos2(p.x, row.top()), p - vec2(0., 19.)], line);
                }
                if i + 1 < items.len() {
                    ui.painter()
                        .line_segment([p + vec2(0., 19.), pos2(p.x, row.bottom())], line);
                }
                ui.painter().circle_filled(p, 17., tint(e.color, BG, 0.11));
                icon(ui, p, e.glyph, 19., e.color);
                let start = x + 59.;
                let stop = r.right() - 169.;
                let max = if e.branch.is_empty() {
                    stop - start
                } else {
                    (stop - start) * 0.51
                };
                clip(ui, pos2(start, cy - 11.), max, e.full, 15., TEXT, true);
                if !e.branch.is_empty() {
                    let size = ui
                        .painter()
                        .layout_no_wrap(e.full.into(), font(15., true), TEXT)
                        .size()
                        .x
                        .min(max);
                    let px = start + size + 13.;
                    let span = (ui
                        .painter()
                        .layout_no_wrap(label.clone(), font(13., false), TEXT)
                        .size()
                        .x
                        + 35.)
                        .min(stop - px);
                    let tag = rect(px, cy - 23., span, 24.);
                    fill(ui, tag, 6., RAISED);
                    icon(
                        ui,
                        tag.left_center() + vec2(13., 0.),
                        if e.local.is_some() {
                            ic::GIT_BRANCH
                        } else {
                            ic::CLOUD
                        },
                        14.,
                        e.color,
                    );
                    clip(
                        ui,
                        pos2(px + 26., cy - 11.),
                        span - 31.,
                        &label,
                        13.,
                        MUTED,
                        false,
                    );
                }
                txt(ui, pos2(start, cy + 13.), e.note, 13.2, MUTED);
                if let Some(id) = e.tip {
                    let dx = ui
                        .painter()
                        .layout_no_wrap(e.note.into(), font(13.2, false), TEXT)
                        .size()
                        .x;
                    ui.painter().text(
                        pos2(start + dx + 16., cy + 13.),
                        Align2::LEFT_CENTER,
                        short(id),
                        FontId::monospace(12.5),
                        DIM,
                    );
                }
                ui.painter().text(
                    pos2(r.right() - 54., cy),
                    Align2::RIGHT_CENTER,
                    age(e.at),
                    font(13.5, false),
                    MUTED,
                );
                icon(
                    ui,
                    pos2(r.right() - 26., cy),
                    ic::CARET_RIGHT,
                    14.,
                    if response.hovered() { ACCENT } else { LINE },
                );
                if i + 1 < items.len() {
                    separator(
                        ui,
                        pos2(start, row.bottom()),
                        row.right_bottom() - vec2(12., 0.),
                    );
                }
            },
        );
        if let Some(i) = selected {
            let e = &items[i];
            if let Some((key, copy)) = e.local {
                let key = key.to_owned();
                let name = branch_label(e.branch).to_owned();
                self.open_local_change(key, copy, &name);
            } else {
                let (full, branch, tip) = (
                    e.full.to_owned(),
                    branch_label(e.branch).to_owned(),
                    e.tip.map(str::to_owned),
                );
                self.open_change(&full, &branch, tip.as_deref());
            }
        }
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub enum Scope {
    All,
    Branches,
    Cloud,
    Local,
}

struct FeedEvent<'a> {
    at: i64,
    full: &'a str,
    note: &'a str,
    glyph: &'static str,
    color: C,
    branch: &'a str,
    tip: Option<&'a str>,
    local: Option<(&'a str, usize)>,
    viewed: Option<inbox::Viewed<'a>>,
}

// Versions up to 0.4.2 wrote French labels into the activity cache.
pub(super) fn is_push(kind: &str) -> bool {
    matches!(kind, "branch_updated" | "Branche mise à jour" | "update")
}

pub(super) fn activity_label(kind: &str) -> (&'static str, C, &str) {
    match kind {
        "branch_deleted" | "Branche supprimée" => {
            (ic::TRASH, RED, tr!("Branch deleted", "Branche supprimée"))
        }
        "branch_created" | "Branche créée" => {
            (ic::GIT_BRANCH, MINT, tr!("Branch created", "Branche créée"))
        }
        "repository_added" | "Nouveau dépôt" => (
            ic::BOOK_BOOKMARK,
            BLUE,
            tr!("New repository", "Nouveau dépôt"),
        ),
        update if is_push(update) => (
            ic::GIT_BRANCH,
            ACCENT,
            tr!("Branch updated", "Branche mise à jour"),
        ),
        other => (ic::GIT_BRANCH, ACCENT, other),
    }
}

#[test]
fn activity_accepts_legacy_labels_and_leaves_unknown_text_intact() {
    for (old, key) in [
        ("Branche mise à jour", "branch_updated"),
        ("update", "branch_updated"),
        ("Branche créée", "branch_created"),
        ("Branche supprimée", "branch_deleted"),
        ("Nouveau dépôt", "repository_added"),
    ] {
        let (icon, color, _) = activity_label(old);
        let (new_icon, new_color, text) = activity_label(key);
        assert_eq!((icon, color), (new_icon, new_color));
        assert_ne!(text, key);
    }
    assert_eq!(activity_label("custom").2, "custom");
}
