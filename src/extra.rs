use super::*;
impl App {
    pub fn settings(&mut self, ui: &mut Ui, r: Rect) {
        let x = r.left();
        let y = r.top();
        let w = r.width();
        bold(ui, pos2(x, y + 18.), tr!("Settings", "Réglages"), 31., TEXT);
        if let Some(lang) = language_switch(
            ui,
            pos2(x + 164., y + 1.),
            self.prefs.language.unwrap_or_default(),
        ) {
            self.set_language(ui.ctx(), lang);
        }
        self.update_settings(ui, r);
        let auth = rect(x, y + 62., w, 166.);
        fill(ui, auth, 13., PANEL);
        icon(ui, pos2(x + 34., y + 95.), ic::GITHUB_LOGO, 25., ACCENT);
        let login = &self.snap.login;
        let label = if login.is_empty() {
            "GitHub".to_owned()
        } else {
            format!("@{login}")
        };
        clip(
            ui,
            pos2(x + 59., y + 94.),
            w - 395.,
            &label,
            18.,
            TEXT,
            true,
        );
        let (status, color) = self.status();
        badge(ui, pos2(x + 22., y + 133.), status, color);
        let description = if self.warning.is_empty() {
            if self.snap.login.is_empty() {
                tr!(
                    "Connect with Git Credential Manager. GitLuneo starts in read-only mode.",
                    "Connexion via Git Credential Manager. Lecture seule dans GitLuneo par défaut."
                )
            } else if !self.prefs.gcm {
                tr!(
                    "Sign in again with Git Credential Manager to resume syncing.",
                    "Reconnecte-toi avec Git Credential Manager pour synchroniser tes dépôts."
                )
            } else if self.write_enabled {
                tr!(
                    "GitLuneo can write to repositories allowed by GitHub.",
                    "Écriture activée dans GitLuneo selon tes droits sur GitHub."
                )
            } else {
                tr!(
                    "Read only in GitLuneo. Local Git operations are still available.",
                    "Lecture seule dans GitLuneo. Tes opérations locales restent disponibles."
                )
            }
        } else {
            &self.warning
        };
        clip(
            ui,
            pos2(x + 22., y + 156.),
            w - 40.,
            description,
            14.,
            if self.warning.is_empty() { MUTED } else { GOLD },
            false,
        );
        if !self.snap.login.is_empty()
            && self.prefs.gcm
            && button(
                ui,
                rect(r.right() - 314., y + 81., 125., 36.),
                "pause",
                if self.prefs.offline {
                    tr!("Resume", "Reprendre")
                } else {
                    "Pause"
                },
                if self.prefs.offline {
                    ic::PLAY
                } else {
                    ic::PAUSE
                },
                false,
            )
        {
            if self.busy || self.running.is_some() {
                self.note(
                    tr!(
                        "Wait for the current operation to finish.",
                        "Attends la fin de l’opération en cours."
                    )
                    .into(),
                );
            } else {
                self.prefs.offline = !self.prefs.offline;
                self.stop_history();
                self.alerts_changed();
                if self.prefs.offline {
                    let _ = self.work.tx.send(Request::Reset);
                } else {
                    self.sync();
                }
            }
        }
        if button(
            ui,
            rect(r.right() - 178., y + 81., 156., 36.),
            "login",
            if self.snap.login.is_empty() {
                tr!("Sign in", "Se connecter")
            } else {
                tr!("GitHub account", "Compte GitHub")
            },
            ic::GITHUB_LOGO,
            self.snap.login.is_empty(),
        ) {
            self.manage_accounts();
        }
        if button(
            ui,
            rect(x + 20., y + 179., 205., 33.),
            "privacy",
            tr!("Privacy and access", "Confidentialité et accès"),
            ic::LOCK_SIMPLE,
            false,
        ) {
            self.privacy(false);
        }
        if !self.snap.login.is_empty() {
            if self.write_enabled
                && button(
                    ui,
                    rect(x + 235., y + 179., 183., 33.),
                    "restrict",
                    tr!("Switch to read only", "Passer en lecture seule"),
                    "",
                    false,
                )
                && !self.busy
                && self.running.is_none()
            {
                self.write_enabled = false;
                self.busy = self
                    .work
                    .tx
                    .send(Request::SetWrite(self.prefs.account.clone(), false))
                    .is_ok();
            }
            if button(
                ui,
                rect(r.right() - 181., y + 179., 160., 33.),
                "revoke",
                tr!("Revoke access", "Révoquer l’accès"),
                ic::SIGN_OUT,
                false,
            ) {
                self.privacy(true);
            }
        }
        let top = y + 246.;
        bold(
            ui,
            pos2(x, top + 18.),
            tr!("Tracked folders", "Dossiers suivis"),
            20.,
            TEXT,
        );
        if button(
            ui,
            rect(r.right() - 310., top, 118., 36.),
            "scan",
            tr!("Scan", "Analyser"),
            ic::ARROW_CLOCKWISE,
            false,
        ) {
            self.scan();
        }
        if button(
            ui,
            rect(r.right() - 181., top, 181., 36.),
            "addroot",
            tr!("Add folder", "Ajouter un dossier"),
            ic::FOLDER_PLUS,
            true,
        ) {
            self.work.choose();
        }
        txt(
            ui,
            pos2(x, top + 59.),
            tr!(
                "Drop a folder here. Removing it from the list keeps all files on disk.",
                "Glisse un dossier ici. Le retirer de la liste conserve tous ses fichiers."
            ),
            14.,
            MUTED,
        );
        let list = rect(x, top + 86., w, (r.bottom() - top - 179.).max(60.));
        rule(ui, list.left_top(), list.right_top());
        if self.prefs.roots.is_empty() {
            center(
                ui,
                list.center(),
                tr!("No tracked folders", "Aucun dossier suivi"),
                15.,
                DIM,
            );
        }
        let mut remove = None;
        rows(
            ui,
            list.shrink(5.),
            "roots",
            54.,
            self.prefs.roots.len(),
            |ui, i, row| {
                let p = &self.prefs.roots[i];
                let y = row.center().y;
                icon(ui, pos2(x + 29., y), ic::FOLDER, 20., MINT);
                clip(
                    ui,
                    pos2(x + 54., y),
                    w - 194.,
                    &p.display().to_string(),
                    14.,
                    TEXT,
                    false,
                );
                let count = self
                    .snap
                    .locals
                    .iter()
                    .filter(|l| l.path.starts_with(p))
                    .count();
                txt(
                    ui,
                    pos2(r.right() - 130., y),
                    &tr_format!(
                        "{count} repo{}",
                        "{count} dépôt{}",
                        if count == 1 { "" } else { "s" }
                    ),
                    13.,
                    MUTED,
                );
                if tool(
                    ui,
                    rect(r.right() - 46., y - 16., 32., 32.),
                    ("remove", i),
                    ic::X,
                    tr!("Stop tracking this folder", "Arrêter de suivre ce dossier"),
                    DIM,
                ) {
                    remove = Some(i);
                }
            },
        );
        if let Some(i) = remove {
            self.prefs.roots.remove(i);
            self.save();
            self.scan();
        }
        let (skipped, missing) = self.scan_counts;
        let text = if self.scanning {
            tr!("Scanning folders…", "Analyse locale…")
        } else if self.prefs.roots.is_empty() {
            tr!(
                "Add a folder to track local branches on this PC.",
                "Ajoute un dossier pour suivre les branches locales de ce PC."
            )
        } else if self.prefs.offline {
            tr!(
                "GitHub paused, watching local folders",
                "GitHub en pause, surveillance locale active"
            )
        } else if skipped == 0 && missing == 0 {
            tr!(
                "Watching local folders and refreshing GitHub every 2 minutes",
                "Surveillance locale active, actualisation de GitHub toutes les 2 minutes"
            )
        } else {
            &tr_format!(
                "Folders skipped (access or depth limits): {skipped}. Unwatched: {missing}",
                "{skipped} dossiers ignorés (accès ou profondeur), {missing} sans surveillance"
            )
        };
        clip(ui, pos2(x, list.bottom() + 23.), w, text, 13., MUTED, false);
        let bottom = r.bottom() - 14.;
        txt(
            ui,
            pos2(x, bottom),
            concat!("GitLuneo v", env!("CARGO_PKG_VERSION")),
            13.,
            DIM,
        );
        if button(
            ui,
            rect(x + 135., bottom - 16., 156., 32.),
            "notifications",
            "Notifications",
            ic::BELL,
            false,
        ) {
            self.page = Page::Notifications;
        }
        if button(
            ui,
            rect(r.right() - 385., bottom - 16., 194., 32.),
            "reset-data",
            tr!("Clear my data", "Effacer mes données"),
            ic::TRASH,
            false,
        ) {
            self.confirm_reset();
        }
        if button(
            ui,
            rect(r.right() - 181., bottom - 16., 181., 32.),
            "cache",
            tr!("Open cache", "Ouvrir le cache"),
            ic::HARD_DRIVE,
            false,
        ) && let Ok(p) = gitluneo::cache::folder()
        {
            self.open(p.display().to_string());
        }
    }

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
                });
            }
            if matches!(self.feed, Scope::All | Scope::Local) {
                for (i, l) in r.copies.iter().enumerate().filter(|(_, l)| l.updated > 0) {
                    let branch = if l.newest_branch.is_empty() {
                        &l.branch
                    } else {
                        &l.newest_branch
                    };
                    items.push(FeedEvent {
                        at: l.updated,
                        full: r.full(),
                        note: tr!("Latest local commit", "Dernier commit local"),
                        glyph: ic::GIT_COMMIT,
                        color: MINT,
                        branch,
                        tip: l.heads.get(branch).map(String::as_str),
                        local: Some((&r.key, i)),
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
                self.select(key);
                self.copy = copy;
                self.compare();
                if let Some(repo) = self.current().cloned() {
                    if let Some(b) = repo
                        .branches(copy)
                        .into_iter()
                        .find(|b| b.name == name && b.local.is_some())
                    {
                        self.history_for(&repo, &b, true);
                    } else {
                        self.show_graph(&repo, Page::Activity, None);
                    }
                }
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
}

// Versions up to 0.4.2 wrote French labels into the activity cache.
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
        "branch_updated" | "Branche mise à jour" | "update" => (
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
