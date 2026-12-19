//! Account choice is explicit. No network request is made by the welcome page
//! until the user signs in or selects a cached Git Credential Manager account.
use super::*;

#[derive(Default)]
pub(super) struct Picker {
    accounts: Vec<String>,
    loading: bool,
    needs_git: bool,
    browser: bool,
    pub connecting: Option<String>,
    problem: String,
    reset: bool,
}
impl Picker {
    pub fn load(work: &Workers) -> Self {
        Self {
            loading: work.tx.send(Request::Accounts(false)).is_ok(),
            ..Default::default()
        }
    }
    pub fn listed(&mut self, data: Result<Vec<String>, String>) {
        self.needs_git = !self.browser && data.is_err();
        self.loading = false;
        self.browser = false;
        match data {
            Ok(accounts) => {
                self.accounts = accounts;
                self.problem.clear();
            }
            Err(err) => self.problem = err,
        }
    }
}

impl App {
    fn can_change_account(&mut self) -> bool {
        if self.busy || self.running.is_some() {
            self.note("Attends la fin de l’opération en cours.".into());
            return false;
        }
        true
    }

    pub(super) fn manage_accounts(&mut self) {
        if self.can_change_account() {
            self.accounts = Some(Picker::load(&self.work));
        }
    }

    pub(super) fn confirm_reset(&mut self) {
        if self.can_change_account() {
            self.accounts = Some(Picker {
                reset: true,
                ..Picker::default()
            });
        }
    }

    pub(super) fn account_error(&mut self, error: String) {
        if let Some(picker) = &mut self.accounts {
            picker.problem = error;
        } else {
            self.warning = error;
        }
    }

    // One active GitHub cache per Windows user. No inactive account's
    // history, favorites or repository list survives a change of identity.
    pub(super) fn clear_remote(&mut self) {
        self.work.loader.cancel();
        self.prefs.account.clear();
        self.prefs.stars.clear();
        self.snap.login.clear();
        self.snap.synced = 0;
        self.snap.remotes.clear();
        self.snap.changes.clear();
        self.selection.clear();
        self.current_branches = Default::default();
        self.changes.clear();
        self.delta_id.clear();
        self.query.clear();
        self.branch_query.clear();
        self.tracked = None;
        self.saved_graph = None;
        self.explorer = Default::default();
        self.checks = None;
        self.warning.clear();
        self.toast = None;
        self.filter = Filter::All;
        self.tab = Tab::Branches;
        self.back = Page::Home;
        self.page = Page::Home;
        self.copy = 0;
        self.feed = extra::Scope::All;
    }

    fn local_mode(&mut self, reset: bool) {
        let _ = self.work.tx.send(Request::Reset);
        self.clear_remote();
        if reset {
            self.prefs = Settings::default();
            self.snap = Snapshot::default();
            self.disk_note.clear();
            self.scan(); // unwatch previous directories
        }
        self.prefs.offline = true;
        self.prefs.onboarded = !reset;
        self.rebuild();
        self.accounts = reset.then(|| Picker::load(&self.work));
        if self.db.is_none() && !cfg!(test) || !self.warning.is_empty() {
            self.account_error(
                "Cache inaccessible. Les anciennes données peuvent rester sur le disque.".into(),
            );
        }
    }

    pub(super) fn account_screen(&mut self, ctx: &Context) {
        let first = !self.prefs.onboarded;
        let connected = !self.snap.login.is_empty();
        let state = self.accounts.as_mut().unwrap();
        let mut choose = None;
        let mut local = false;
        let mut back = false;
        let mut reset = false;
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let bounds = ui.max_rect();
                let x = bounds.center().x - 230.;
                let y = (bounds.center().y - 296.).max(8.);
                let logo = rect(x + 146., y, 40., 40.);
                ui.painter()
                    .image(self.logo.id(), logo, rect(0., 0., 1., 1.), C::WHITE);
                bold(ui, pos2(x + 194., y + 20.), "GitLuneo", 24., TEXT);
                landscape::draw(ui, &self.landscape, rect(x - 25., y + 43., 510., 148.));
                if state.reset {
                    center(
                        ui,
                        pos2(x + 230., y + 221.),
                        "Effacer les données de GitLuneo ?",
                        23.,
                        TEXT,
                    );
                    txt(
                        ui,
                        pos2(x, y + 267.),
                        "Le cache, les favoris et les réglages seront effacés.",
                        15.,
                        TEXT,
                    );
                    txt(
                        ui,
                        pos2(x, y + 298.),
                        "Tes dépôts et tes identifiants dans Git resteront intacts.",
                        14.,
                        MUTED,
                    );
                    back = button(
                        ui,
                        rect(x, y + 345., 215., 42.),
                        "back",
                        "Annuler",
                        "",
                        false,
                    );
                    let r = rect(x + 230., y + 345., 230., 42.);
                    let erase = hit(ui, r, "confirm-reset");
                    fill(
                        ui,
                        r,
                        8.,
                        tint(RED, BG, if erase.hovered() { 0.24 } else { 0.14 }),
                    );
                    center(ui, r.center(), "Effacer les données", 14., RED);
                    reset = erase.clicked();
                    return;
                }
                center(
                    ui,
                    pos2(x + 230., y + 205.),
                    if first {
                        "Bienvenue dans GitLuneo"
                    } else {
                        "Compte GitHub"
                    },
                    26.,
                    TEXT,
                );
                let info = if first {
                    "Rassemble tes dépôts GitHub et tes projets locaux."
                } else if connected {
                    "Changer de compte remplace l’activité et les favoris."
                } else {
                    "Choisis un compte pour synchroniser tes dépôts."
                };
                ui.painter().text(
                    pos2(x + 230., y + 241.),
                    Align2::CENTER_CENTER,
                    info,
                    font(14., false),
                    MUTED,
                );
                if state.browser || state.connecting.is_some() {
                    ui.put(
                        rect(x + 217., y + 302., 26., 26.),
                        Spinner::new().size(22.).color(ACCENT),
                    );
                    center(
                        ui,
                        pos2(x + 230., y + 362.),
                        if state.browser {
                            "Termine la connexion dans ton navigateur."
                        } else {
                            "Synchronisation des dépôts…"
                        },
                        15.,
                        TEXT,
                    );
                    return;
                }
                let start = y + 274.;
                let mut cursor = start;
                if !state.accounts.is_empty() {
                    txt(
                        ui,
                        pos2(x, cursor),
                        "Comptes GitHub disponibles sur ce PC",
                        13.,
                        DIM,
                    );
                    cursor += 16.;
                    let h = state.accounts.len().min(2) as f32 * 42.;
                    rows(
                        ui,
                        rect(x, cursor, 460., h),
                        "accounts",
                        42.,
                        state.accounts.len(),
                        |ui, i, row| {
                            let name = &state.accounts[i];
                            let r = row.shrink2(vec2(0., 2.));
                            let action = hit(ui, r, ("choose", name));
                            fill(ui, r, 8., if action.hovered() { RAISED } else { PANEL });
                            icon(
                                ui,
                                r.left_center() + vec2(23., 0.),
                                ic::GITHUB_LOGO,
                                19.,
                                ACCENT,
                            );
                            clip(
                                ui,
                                r.left_center() + vec2(44., 0.),
                                360.,
                                &format!("@{name}"),
                                14.,
                                TEXT,
                                true,
                            );
                            icon(
                                ui,
                                r.right_center() - vec2(24., 0.),
                                if self.snap.login.eq_ignore_ascii_case(name) {
                                    ic::CHECK
                                } else {
                                    ic::ARROW_RIGHT
                                },
                                16.,
                                MUTED,
                            );
                            if action.clicked() {
                                choose = Some(name.clone());
                            }
                        },
                    );
                    cursor += h + 9.;
                }
                if state.loading {
                    center(
                        ui,
                        pos2(x + 230., cursor + 20.),
                        "Recherche des comptes GitHub sur ce PC…",
                        14.,
                        MUTED,
                    );
                }
                let login = if state.needs_git {
                    "Télécharger Git pour Windows"
                } else if state.accounts.is_empty() {
                    "Se connecter avec GitHub"
                } else {
                    "Ajouter ou reconnecter un compte"
                };
                if !state.loading
                    && button(
                        ui,
                        rect(x, cursor, 460., 42.),
                        "browser",
                        login,
                        if state.needs_git {
                            ic::ARROW_SQUARE_OUT
                        } else {
                            ic::GITHUB_LOGO
                        },
                        true,
                    )
                {
                    if state.needs_git {
                        let _ = open::that("https://gitforwindows.org/");
                    } else {
                        state.problem.clear();
                        state.browser = self.work.tx.send(Request::Accounts(true)).is_ok();
                    }
                }
                cursor += 50.;
                local = button(
                    ui,
                    rect(x, cursor, 460., 39.),
                    "local",
                    if connected {
                        "Déconnecter GitLuneo"
                    } else {
                        "Continuer en local"
                    },
                    if connected {
                        ic::SIGN_OUT
                    } else {
                        ic::FOLDER_OPEN
                    },
                    false,
                );
                cursor += 52.;
                if !first {
                    back = button(
                        ui,
                        rect(x + 160., cursor, 140., 30.),
                        "cancel-account",
                        "Retour",
                        ic::ARROW_LEFT,
                        false,
                    );
                    cursor += 42.;
                }
                if !state.problem.is_empty() {
                    clip(ui, pos2(x, cursor), 460., &state.problem, 13., GOLD, false);
                    let msg = rect(x, cursor - 12., 460., 24.);
                    ui.interact(msg, ui.id().with("account-error"), Sense::hover())
                        .on_hover_text(&state.problem);
                    cursor += 25.;
                    if button(
                        ui,
                        rect(x + 151., cursor - 8., 158., 31.),
                        "refresh",
                        "Réessayer",
                        ic::ARROW_CLOCKWISE,
                        false,
                    ) {
                        *state = Picker::load(&self.work);
                    }
                } else {
                    let info = if connected {
                        "Les dossiers locaux et les comptes de Git restent sur ce PC."
                    } else {
                        "GitHub.com via Git Credential Manager. Aucun compte requis en local."
                    };
                    ui.painter().text(
                        pos2(x + 230., cursor + 6.),
                        Align2::CENTER_CENTER,
                        info,
                        font(12.5, false),
                        DIM,
                    );
                }
            });
        if let Some(name) = choose {
            if self.work.tx.send(Request::Sync(name.clone())).is_ok() {
                self.busy = true;
                state.connecting = Some(name);
                state.problem.clear();
            }
        } else if local || reset {
            self.local_mode(reset);
        } else if back
            || (!first
                && !state.browser
                && state.connecting.is_none()
                && ctx.input(|i| i.key_pressed(Key::Escape)))
        {
            self.accounts = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn signed_in(ctx: &Context) -> App {
        let mut a = App::new(ctx);
        a.snap.replace_remote(
            "alice".into(),
            vec![Remote {
                full: "alice/private".into(),
                ..Default::default()
            }],
        );
        a.prefs.account = "alice".into();
        a.prefs.offline = false;
        a.prefs.stars.insert("alice/private".into());
        a.prefs.roots.push("example".into());
        a.snap.changes.push(Change {
            full: "alice/private".into(),
            what: "test".into(),
            branch: "topic".into(),
            at: 1,
            tip: None,
        });
        a.rebuild();
        a
    }
    fn switch(a: &mut App, ctx: &Context, result: Result<(String, Vec<Remote>), String>) {
        a.accounts = Some(Picker {
            connecting: Some("bob".into()),
            ..Default::default()
        });
        a.busy = true;
        a.work.port.send(Event::Sync(result));
        a.tick(ctx);
    }
    #[test]
    fn switching_accounts_replaces_only_the_github_cache() {
        let ctx = Context::default();
        let mut app = signed_in(&ctx);
        switch(
            &mut app,
            &ctx,
            Ok((
                "bob".into(),
                vec![Remote {
                    full: "bob/repo".into(),
                    ..Default::default()
                }],
            )),
        );
        assert_eq!(app.snap.login, "bob");
        assert_eq!(app.repos.len(), 1);
        assert_eq!(app.repos[0].full(), "bob/repo");
        assert!(app.prefs.stars.is_empty() && app.snap.changes.is_empty());
        assert_eq!(app.prefs.roots.len(), 1);
        assert!(app.accounts.is_none());
    }
    #[test]
    fn failed_or_mismatched_selection_does_not_replace_an_existing_account() {
        let ctx = Context::default();
        let mut app = signed_in(&ctx);
        for answer in [Err("No network".into()), Ok(("other".into(), vec![]))] {
            switch(&mut app, &ctx, answer);
            assert_eq!(app.snap.login, "alice");
            assert_eq!(app.prefs.account, "alice");
            assert!(!app.accounts.as_ref().unwrap().problem.is_empty());
            assert_eq!(app.repos[0].full(), "alice/private");
        }
    }
    #[test]
    fn disconnect_blocks_silent_login_and_reset_forgets_folders() {
        let ctx = Context::default();
        let mut app = signed_in(&ctx);
        app.local_mode(false);
        app.sync();
        assert!(!app.busy && app.prefs.offline);
        assert!(app.prefs.account.is_empty() && app.snap.remotes.is_empty());
        assert!(app.prefs.onboarded && app.prefs.roots.len() == 1);
        app.local_mode(true);
        assert!(app.prefs.roots.is_empty() && !app.prefs.onboarded);
        assert!(app.accounts.is_some());
    }
}
