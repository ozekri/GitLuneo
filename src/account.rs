//! GitHub authorization is handled by Git Credential Manager, off the UI thread.
use super::*;
use gitluneo::auth;

#[derive(Default)]
pub(super) struct Picker {
    accounts: Vec<String>,
    loading: bool,
    missing_git: bool,
    pub connecting: Option<String>,
    pub flow: Option<auth::SignIn>,
    problem: String,
    reset: bool,
    legacy: bool,
    privacy: bool,
    pub(super) write: bool,
    revoke: bool,
    from_settings: bool,
}

impl Picker {
    pub fn privacy(work: &Workers, legacy: bool) -> Self {
        Self {
            privacy: true,
            legacy,
            ..Self::load(work)
        }
    }
    pub fn migration(work: &Workers) -> Self {
        Self {
            legacy: true,
            ..Self::load(work)
        }
    }

    fn show_privacy(&mut self, ui: &mut Ui, area: Rect, signed_in: bool) -> bool {
        let x = area.left();
        let y = area.top();
        let w = area.width();
        bold(
            ui,
            pos2(x + 46., y + 21.),
            tr!("Privacy and access", "Confidentialité et accès"),
            26.,
            TEXT,
        );
        bold(ui, pos2(x, y + 76.), "Git Credential Manager", 19., TEXT);
        for (i, line) in [
            tr!(
                "GitHub may grant read and write access to public and private repositories,",
                "GitHub peut accorder la lecture et l’écriture sur les dépôts publics et privés,"
            ),
            tr!(
                "workflows and gists. Review the authorization on GitHub.",
                "les workflows et les gists. Vérifie l’autorisation sur GitHub."
            ),
            tr!(
                "GitLuneo connects directly to GitHub. Windows stores your session.",
                "GitLuneo communique directement avec GitHub. Windows garde ta session."
            ),
            tr!(
                "Local history and repository names are cached on this PC without encryption.",
                "Le cache local contient l’historique et les noms des dépôts en clair."
            ),
        ]
        .iter()
        .enumerate()
        {
            txt(ui, pos2(x, y + 110. + i as f32 * 23.), line, 14., MUTED);
        }
        bold(
            ui,
            pos2(x, y + 234.),
            tr!("Actions in GitLuneo", "Actions dans GitLuneo"),
            19.,
            TEXT,
        );
        txt(
            ui,
            pos2(x, y + 266.),
            tr!(
                "These limits apply only in GitLuneo. GitHub permissions stay the same.",
                "Ce choix limite GitLuneo uniquement. Tes droits GitHub restent identiques."
            ),
            14.,
            GOLD,
        );
        if signed_in {
            let width = (w - 12.) / 2.;
            for (i, title, detail) in [
                (
                    0,
                    tr!("Read only", "Lecture seule"),
                    tr!(
                        "Browse and clone repositories",
                        "Consulter et cloner les dépôts"
                    ),
                ),
                (
                    1,
                    tr!("Read and write", "Lecture et écriture"),
                    tr!(
                        "Also push, merge and delete branches",
                        "Aussi pousser, fusionner et supprimer"
                    ),
                ),
            ] {
                let b = rect(x + i as f32 * (width + 12.), y + 296., width, 80.);
                let selected = self.write == (i == 1);
                let r = hit(ui, b, ("mode", i)).on_hover_cursor(CursorIcon::PointingHand);
                fill(
                    ui,
                    b,
                    12.,
                    if selected {
                        TINT
                    } else if r.hovered() {
                        RAISED
                    } else {
                        PANEL
                    },
                );
                bold(
                    ui,
                    b.min + vec2(16., 24.),
                    title,
                    16.,
                    if selected { ACCENT } else { TEXT },
                );
                if selected {
                    icon(ui, b.right_top() + vec2(-20., 24.), ic::CHECK, 18., ACCENT);
                }
                txt(ui, b.min + vec2(16., 53.), detail, 13., MUTED);
                if r.clicked() {
                    self.write = i == 1;
                }
            }
        } else {
            txt(
                ui,
                pos2(x, y + 313.),
                tr!(
                    "New sign-ins start in read-only mode. Enable remote writes later in Settings.",
                    "Lecture seule à la connexion. Active l’écriture dans les réglages si besoin."
                ),
                14.,
                TEXT,
            );
        }
        txt(
            ui,
            pos2(x, y + 410.),
            tr!(
                "Revoking Git Credential Manager on GitHub can affect other Git tools.",
                "Révoquer Git Credential Manager sur GitHub peut affecter tes autres outils Git."
            ),
            14.,
            MUTED,
        );
        if button(
            ui,
            rect(x, y + 444., w, 36.),
            "old-auth",
            tr!(
                "Manage old GitLuneo tokens on GitHub",
                "Gérer les anciens jetons GitLuneo sur GitHub"
            ),
            ic::ARROW_SQUARE_OUT,
            false,
        ) && open::that_detached("https://github.com/settings/personal-access-tokens").is_err()
        {
            self.problem = tr!("Could not open GitHub.", "Impossible d’ouvrir GitHub.").into();
        }
        if !self.problem.is_empty() {
            clip(ui, pos2(x, y + 498.), w, &self.problem, 13., GOLD, false);
        }
        if button(
            ui,
            rect(x, y + 522., 150., 36.),
            "return",
            tr!("Back", "Retour"),
            ic::ARROW_LEFT,
            false,
        ) || ui.input(|i| i.key_pressed(Key::Escape))
        {
            self.privacy = false;
        }
        signed_in
            && button(
                ui,
                rect(area.right() - 216., y + 522., 216., 36.),
                "apply",
                tr!("Save access settings", "Enregistrer les droits"),
                ic::CHECK,
                true,
            )
    }
    pub fn load(work: &Workers) -> Self {
        Self {
            loading: !cfg!(test) && work.tx.send(Request::Accounts).is_ok(),
            ..Default::default()
        }
    }
    pub fn listed(&mut self, data: Result<Vec<String>, String>, available: bool) {
        self.missing_git = !available;
        self.loading = false;
        match data {
            Ok(accounts) => {
                self.accounts = accounts;
            }
            Err(err) => self.problem = err,
        }
    }
}

impl App {
    fn can_change_account(&mut self) -> bool {
        if self.busy || self.running.is_some() {
            self.note(
                tr!(
                    "Wait for the current operation to finish.",
                    "Attends la fin de l’opération en cours."
                )
                .into(),
            );
            return false;
        }
        true
    }

    pub(super) fn manage_accounts(&mut self) {
        if self.can_change_account() {
            let mut picker = Picker::load(&self.work);
            picker.write = self.write_enabled;
            picker.legacy = !self.prefs.gcm && !self.snap.login.is_empty();
            self.accounts = Some(picker);
        }
    }

    pub(super) fn privacy(&mut self, revoke: bool) {
        if self.can_change_account() {
            let mut picker =
                Picker::privacy(&self.work, !self.prefs.gcm && !self.snap.login.is_empty());
            picker.write = self.write_enabled;
            picker.revoke = revoke;
            picker.from_settings = true;
            self.accounts = Some(picker);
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
        self.inbox.reset();
        self.work.loader.cancel();
        self.write_enabled = false;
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

    pub(super) fn local_mode(&mut self, reset: bool) {
        if !cfg!(test) {
            let _ = self
                .work
                .tx
                .send(Request::Forget(self.prefs.account.clone(), reset));
        }
        self.clear_remote();
        if reset {
            self.prefs = Settings {
                language: Some(Language::current()),
                ..Default::default()
            };
            self.snap = Snapshot::default();
            self.scan_counts = (0, 0);
            self.scan(); // unwatch previous directories
        }
        self.prefs.gcm = false;
        self.prefs.offline = true;
        self.prefs.onboarded = !reset;
        self.rebuild();
        self.accounts = reset.then(|| Picker::load(&self.work));
        if self.db.is_none() && !cfg!(test) || !self.warning.is_empty() {
            self.account_error(
                tr!(
                    "Can't access the cache. Some data may remain on disk.",
                    "Cache inaccessible. Les anciennes données peuvent rester sur le disque."
                )
                .into(),
            );
        }
    }

    pub(super) fn account_screen(&mut self, ctx: &Context) {
        let first = !self.prefs.onboarded;
        let connected = !self.snap.login.is_empty();
        let state = self.accounts.as_mut().unwrap();
        let mut choose = None;
        let mut submitted = None;
        let mut save_access = false;
        let mut picked = None;
        let mut revoke = false;
        let was_privacy = state.privacy;
        let mut local = false;
        let mut back = false;
        let mut reset = false;
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let bounds = ui.max_rect();
                picked = language_switch(
                    ui,
                    pos2(bounds.right() - 182., bounds.top() + 16.),
                    self.prefs.language.unwrap_or_default(),
                );
                let x = bounds.center().x - 230.;
                let y = (bounds.center().y - 296.).max(8.);
                if state.revoke {
                    let mid = x + 230.;
                    center(
                        ui,
                        pos2(mid, y + 152.),
                        tr!("Revoke GitLuneo access", "Révoquer l’accès de GitLuneo"),
                        24.,
                        TEXT,
                    );
                    center(
                        ui,
                        pos2(mid, y + 207.),
                        tr!(
                            "This removes the account, its cache and favorites from this PC.",
                            "Ton compte, son cache et ses favoris seront retirés de ce PC."
                        ),
                        14.,
                        MUTED,
                    );
                    center(
                        ui,
                        pos2(mid, y + 230.),
                        tr!(
                            "Your local projects will stay intact.",
                            "Tes projets locaux resteront intacts."
                        ),
                        14.,
                        MUTED,
                    );
                    center(
                        ui,
                        pos2(mid, y + 278.),
                        if state.legacy {
                            tr!(
                                "Remove your old GitLuneo token on GitHub.",
                                "Supprime ton ancien jeton GitLuneo sur GitHub."
                            )
                        } else {
                            tr!(
                                "On GitHub, revoke Git Credential Manager.",
                                "Sur GitHub, révoque Git Credential Manager."
                            )
                        },
                        15.,
                        TEXT,
                    );
                    center(
                        ui,
                        pos2(mid, y + 304.),
                        tr!(
                            "Revoking shared access may affect other Git tools.",
                            "La révocation peut affecter tes autres outils Git."
                        ),
                        14.,
                        GOLD,
                    );
                    revoke = button(
                        ui,
                        rect(x, y + 345., 460., 42.),
                        "revoke-confirm",
                        tr!("Sign out and open GitHub", "Déconnecter et ouvrir GitHub"),
                        ic::ARROW_SQUARE_OUT,
                        true,
                    );
                    back = button(
                        ui,
                        rect(x + 155., y + 402., 150., 36.),
                        "stay",
                        tr!("Cancel", "Annuler"),
                        "",
                        false,
                    ) || ui.input(|i| i.key_pressed(Key::Escape));
                    return;
                }
                if state.privacy && state.connecting.is_none() {
                    ui.painter().image(
                        self.logo.id(),
                        rect(bounds.center().x - 290., y + 5., 34., 34.),
                        rect(0., 0., 1., 1.),
                        C::WHITE,
                    );
                    save_access = state.show_privacy(
                        ui,
                        rect(bounds.center().x - 290., y, 580., 580.),
                        connected && self.prefs.gcm,
                    );
                    return;
                }
                let logo = rect(x + 146., y, 40., 40.);
                ui.painter()
                    .image(self.logo.id(), logo, rect(0., 0., 1., 1.), C::WHITE);
                bold(ui, pos2(x + 194., y + 20.), "GitLuneo", 24., TEXT);
                landscape::draw(ui, &self.landscape, rect(x - 25., y + 43., 510., 148.));
                if state.reset {
                    center(
                        ui,
                        pos2(x + 230., y + 221.),
                        tr!("Clear GitLuneo data?", "Effacer les données de GitLuneo ?"),
                        23.,
                        TEXT,
                    );
                    txt(
                        ui,
                        pos2(x, y + 267.),
                        tr!(
                            "This clears GitLuneo sessions, cache and preferences.",
                            "Sessions GitLuneo, cache et préférences seront effacés."
                        ),
                        15.,
                        TEXT,
                    );
                    txt(
                        ui,
                        pos2(x, y + 298.),
                        tr!(
                            "Your repositories and Git credentials will stay intact.",
                            "Tes dépôts et tes identifiants dans Git resteront intacts."
                        ),
                        14.,
                        MUTED,
                    );
                    back = button(
                        ui,
                        rect(x, y + 345., 215., 42.),
                        "back",
                        tr!("Cancel", "Annuler"),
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
                    center(
                        ui,
                        r.center(),
                        tr!("Clear data", "Effacer les données"),
                        14.,
                        RED,
                    );
                    reset = erase.clicked();
                    return;
                }
                center(
                    ui,
                    pos2(x + 230., y + 205.),
                    if first {
                        tr!("Welcome to GitLuneo", "Bienvenue dans GitLuneo")
                    } else {
                        tr!("GitHub account", "Compte GitHub")
                    },
                    26.,
                    TEXT,
                );
                let info = if state.missing_git {
                    tr!("Git is missing. Download Setup, then close GitLuneo and run it.", "Git incomplet. Télécharge l’installeur, ferme GitLuneo et lance-le.")
                } else if state.legacy {
                    tr!(
                        "Sign in with the same account to keep your favorites.",
                        "Reconnecte le même compte pour garder tes favoris."
                    )
                } else if first {
                    tr!(
                        "See your GitHub repositories and local projects in one place.",
                        "Rassemble tes dépôts GitHub et tes projets locaux."
                    )
                } else if connected {
                    tr!(
                        "Switching accounts replaces activity and favorites.",
                        "Changer de compte remplace l’activité et les favoris."
                    )
                } else {
                    tr!(
                        "Choose an account to sync your repositories.",
                        "Choisis un compte pour synchroniser tes dépôts."
                    )
                };
                ui.painter().text(
                    pos2(x + 230., y + 241.),
                    Align2::CENTER_CENTER,
                    info,
                    font(14., false),
                    MUTED,
                );
                if state.connecting.is_some() {
                    ui.put(
                        rect(x + 217., y + 302., 26., 26.),
                        Spinner::new().size(22.).color(ACCENT),
                    );
                    center(
                        ui,
                        pos2(x + 230., y + 358.),
                        if state.flow.is_some() {
                            tr!(
                                "Complete sign-in with Git Credential Manager…",
                                "Termine la connexion avec Git Credential Manager…"
                            )
                        } else {
                            tr!("Syncing repositories…", "Synchronisation des dépôts…")
                        },
                        15.,
                        TEXT,
                    );
                    if let Some(flow) = &state.flow
                        && (button(
                            ui,
                            rect(x + 150., y + 401., 160., 36.),
                            "cancel-login",
                            tr!("Cancel", "Annuler"),
                            "",
                            false,
                        ) || ui.input(|i| i.key_pressed(Key::Escape)))
                    {
                        flow.cancel();
                    }
                    return;
                }
                let start = y + 274.;
                let mut cursor = start;
                if !state.accounts.is_empty() {
                    txt(
                        ui,
                        pos2(x, cursor),
                        tr!(
                            "GitLuneo sessions on this PC",
                            "Sessions GitLuneo sur ce PC"
                        ),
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
                        tr!(
                            "Looking for GitHub accounts on this PC…",
                            "Recherche des comptes GitHub sur ce PC…"
                        ),
                        14.,
                        MUTED,
                    );
                }
                let label = if state.missing_git {
                    tr!("Download GitLuneo Setup", "Télécharger l’installeur GitLuneo")
                } else if state.accounts.is_empty() {
                    tr!("Sign in with Git", "Se connecter avec Git")
                } else {
                    tr!("Sign in with another account", "Connecter un autre compte")
                };
                if !state.loading
                    && button(
                        ui,
                        rect(x, cursor, 460., 42.),
                        "browser",
                        label,
                        ic::GITHUB_LOGO,
                        true,
                    )
                {
                    if state.missing_git {
                        if open::that_detached("https://github.com/ozekri/GitLuneo/releases/latest/download/GitLuneo-Setup-x64.exe").is_err(){
                            state.problem=tr!("Could not open GitHub Releases.", "Impossible d’ouvrir GitHub Releases.").into();
                        }
                    } else { submitted = Some(auth::Method::Browser); }
                }
                cursor += 50.;
                if !state.loading && button(
                    ui,rect(x, cursor, 460., 36.),"device",
                    if state.missing_git {tr!("Check again after setup","Vérifier après installation")}
                    else {tr!("Use a device code instead", "Utiliser un code de connexion")},
                    if state.missing_git {ic::ARROW_CLOCKWISE}else{ic::KEY},false,
                ) {
                    if state.missing_git {
                        state.loading=self.work.tx.send(Request::Accounts).is_ok();
                        state.problem.clear();
                    } else { submitted = Some(auth::Method::Device); }
                }
                cursor += 44.;
                if state.legacy && connected {
                    back = button(
                        ui,
                        rect(x, cursor, 460., 36.),
                        "keep-offline",
                        tr!("Keep browsing offline", "Continuer hors ligne"),
                        ic::FOLDER_OPEN,
                        false,
                    );
                } else {
                    local = button(
                        ui,
                        rect(x, cursor, 460., 36.),
                        "local",
                        if connected {
                            tr!("Sign out of GitLuneo", "Déconnecter GitLuneo")
                        } else {
                            tr!("Continue locally", "Continuer en local")
                        },
                        if connected {
                            ic::SIGN_OUT
                        } else {
                            ic::FOLDER_OPEN
                        },
                        false,
                    );
                }
                cursor += 43.;
                if button(
                    ui,
                    rect(
                        x,
                        cursor,
                        if !first && !state.legacy { 290. } else { 460. },
                        30.,
                    ),
                    "privacy",
                    tr!("Privacy and access", "Confidentialité et accès"),
                    ic::LOCK_SIMPLE,
                    false,
                ) {
                    state.privacy = true;
                    state.problem.clear();
                }
                if !first && !state.legacy {
                    back = button(
                        ui,
                        rect(x + 300., cursor, 160., 30.),
                        "cancel-account",
                        tr!("Back", "Retour"),
                        ic::ARROW_LEFT,
                        false,
                    );
                }
                cursor += 50.;
                center(
                    ui,
                    pos2(x + 230., cursor),
                    tr!(
                        "Git Credential Manager may request write access on GitHub.",
                        "Git Credential Manager peut demander l’écriture sur GitHub."
                    ),
                    13.,
                    MUTED,
                );
                if !state.problem.is_empty() {
                    clip(
                        ui,
                        pos2(x, cursor + 24.),
                        460.,
                        &state.problem,
                        13.,
                        GOLD,
                        false,
                    );
                    ui.interact(
                        rect(x, cursor + 10., 460., 26.),
                        ui.id().with("account-error"),
                        Sense::hover(),
                    )
                    .on_hover_text(&state.problem);
                } else {
                    center(
                        ui,
                        pos2(x + 230., cursor + 22.),
                        tr!(
                            "New sign-ins start in read-only mode in GitLuneo.",
                            "Toute nouvelle connexion démarre en lecture seule dans GitLuneo."
                        ),
                        13.,
                        DIM,
                    );
                }
            });
        if let Some(lang) = picked {
            state.problem.clear();
            self.set_language(ctx, lang);
            return;
        }
        if save_access {
            if self.write_enabled != state.write {
                self.write_enabled = false;
                self.busy = self
                    .work
                    .tx
                    .send(Request::SetWrite(self.prefs.account.clone(), state.write))
                    .is_ok();
            }
            self.accounts = None;
        } else if let Some(method) = submitted {
            let flow = auth::SignIn::new(method);
            if self.work.tx.send(Request::Connect(flow.clone())).is_ok() {
                state.flow = Some(flow);
                state.connecting = Some(String::new());
                self.busy = true;
                state.problem.clear();
            } else {
                state.problem = tr!(
                    "Could not start sign-in.",
                    "Impossible de lancer la connexion."
                )
                .into();
            }
        } else if revoke {
            let url = if state.legacy {
                "https://github.com/settings/personal-access-tokens"
            } else {
                auth::REVOKE
            };
            self.local_mode(false);
            self.page = Page::Settings;
            if open::that_detached(url).is_err() {
                self.warning = tr_format!(
                    "Finish revoking access at {url}",
                    "Révocation à terminer sur {url}"
                );
            } else {
                self.note(
                    tr!(
                        "Finish revoking access on GitHub.",
                        "Termine la révocation dans GitHub."
                    )
                    .into(),
                );
            }
        } else if let Some(name) = choose {
            if self.work.tx.send(Request::Sync(name.clone())).is_ok() {
                self.busy = true;
                state.connecting = Some(name);
                state.problem.clear();
            } else {
                state.problem = tr!(
                    "Could not start syncing.",
                    "Impossible de lancer la synchronisation."
                )
                .into();
            }
        } else if local || reset {
            self.local_mode(reset);
        } else if back
            || (state.from_settings && was_privacy && !state.privacy)
            || (!first
                && !was_privacy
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
    #[test]
    fn failed_permission_change_keeps_local_workspace_paused() {
        let ctx = Context::default();
        let mut a = signed_in(&ctx);
        a.prefs.gcm = true;
        a.write_enabled = true;
        a.work.port.send(Event::AccessChanged(Err("vault".into())));
        a.tick(&ctx);
        assert!(a.prefs.offline && !a.prefs.gcm && !a.write_enabled);
        assert!(a.prefs.stars.contains("alice/private"));
        assert_eq!(a.snap.login, "alice");
    }

    #[test]
    fn gcm_cancellation_keeps_choice_and_success_leaves_the_picker() {
        let ctx = Context::default();
        let mut a = signed_in(&ctx);
        a.prefs.offline = true;
        a.accounts = Some(Picker::migration(&a.work));
        for fail in [true, false] {
            let p = a.accounts.as_mut().unwrap();
            p.listed(Ok(vec![]), false);
            assert!(p.missing_git);
            p.listed(Ok(vec![]), true);
            assert!(!p.missing_git);
            p.flow = Some(auth::SignIn::new(auth::Method::Browser));
            p.connecting = Some(String::new());
            a.busy = true;
            a.work.port.send(Event::Sync(if fail {
                Err("Cancelled".into())
            } else {
                Ok(("alice".into(), a.snap.remotes.clone(), false))
            }));
            a.tick(&ctx);
            assert!(!a.busy && !a.write_enabled);
            if fail {
                let p = a.accounts.as_ref().unwrap();
                assert!(p.flow.is_none() && p.connecting.is_none());
                assert_eq!(p.problem, "Cancelled");
                assert!(a.prefs.offline);
            }
        }
        assert!(a.prefs.gcm && !a.prefs.offline && a.accounts.is_none());
        assert_eq!(a.page, Page::Home);
        assert!(a.prefs.stars.contains("alice/private"));
    }

    #[test]
    fn pat_profile_is_never_treated_as_a_git_login() {
        let mut prefs: Settings =
            serde_json::from_str(r#"{"fine_grained":true,"onboarded":true}"#).unwrap();
        let snap = Snapshot {
            login: "demo".into(),
            ..Default::default()
        };
        assert!(prepare_session(&mut prefs, &snap));
        assert!(prefs.offline && !prefs.gcm);
    }
    #[test]
    fn old_account_requires_consent_before_any_background_fetch() {
        let mut prefs = Settings::default();
        let snapshot = Snapshot {
            login: "demo".into(),
            ..Default::default()
        };
        assert!(prepare_session(&mut prefs, &snapshot));
        assert!(prefs.offline && prefs.onboarded);
        assert_eq!(prefs.account, "demo");
        prefs.gcm = true;
        prefs.offline = false;
        assert!(!prepare_session(&mut prefs, &snapshot));
        assert!(!prefs.offline);
    }

    #[test]
    fn scope_changes_keep_favorites_but_clear_removed_repositories() {
        let ctx = Context::default();
        let mut a = signed_in(&ctx);
        for write in [false, true, false] {
            a.accounts = Some(Picker {
                connecting: Some(String::new()),
                ..Default::default()
            });
            a.busy = true;
            a.work.port.send(Event::Sync(Ok((
                "alice".into(),
                vec![Remote {
                    full: "alice/private".into(),
                    ..Default::default()
                }],
                write,
            ))));
            a.tick(&ctx);
            assert!(a.accounts.is_none() && a.prefs.gcm);
            assert_eq!(a.write_enabled, write);
            assert!(a.prefs.stars.contains("alice/private"));
            assert_eq!(a.prefs.roots.len(), 1);
        }
        a.work
            .port
            .send(Event::Sync(Ok(("alice".into(), vec![], false))));
        a.tick(&ctx);
        assert!(a.snap.remotes.is_empty() && a.snap.changes.is_empty());
    }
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
        a.work.port.send(Event::Sync(
            result.map(|(user, repos)| (user, repos, false)),
        ));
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
