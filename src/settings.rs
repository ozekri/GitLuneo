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
            && self.can_change_account()
        {
            self.prefs.offline = !self.prefs.offline;
            self.stop_history();
            self.inbox.restrict(&self.prefs, &self.snap);
            self.save_workspace();
            if self.prefs.offline {
                let _ = self.work.tx.send(Request::Reset);
            } else {
                self.sync();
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
                && !self.refresh.busy
                && self.running.is_none()
            {
                self.set_write_access(false);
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
            self.save_workspace();
            self.scan();
        }
        let (skipped, missing) = self.refresh.scan_counts;
        let text = if self.refresh.scanning {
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
}
