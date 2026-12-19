//! Consent and token entry. Only an explicit click or paste reaches this screen.
//! No token is ever painted, copied into a text editor, or saved to the UI cache.
use super::*;
use gitluneo::auth;

#[derive(Default)]
pub(super) struct Picker {
    accounts: Vec<String>,
    loading: bool,
    pub connecting: Option<String>,
    problem: String,
    reset: bool,
    legacy: bool,
    privacy: bool,
    pub(super) write: bool,
    grant: Option<auth::Grant>,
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

    fn open(&mut self, url: &str) {
        self.problem.clear();
        if open::that_detached(url).is_err() {
            self.problem = tr!(
                "Can't open your browser. Go to GitHub developer settings.",
                "Navigateur indisponible. Ouvre les paramètres développeur de GitHub."
            )
            .into();
        }
    }

    fn choose_mode(&mut self, write: bool) {
        if self.write != write {
            self.grant = None;
            self.problem.clear();
            self.write = write;
        }
    }

    fn accept_paste(&mut self, value: &str) {
        self.grant = None;
        match auth::Grant::new(value, self.write) {
            Ok(grant) => {
                self.grant = Some(grant);
                self.problem.clear();
            }
            Err(e) => self.problem = e.to_string(),
        }
    }

    fn consent(&mut self, ui: &mut Ui, area: Rect, connected: bool) -> Option<auth::Grant> {
        let x = area.left();
        let y = area.top();
        let w = area.width();
        let mid = x + w / 2.;
        bold(
            ui,
            pos2(x + 46., y + 21.),
            tr!("Privacy and access", "Confidentialité et accès"),
            26.,
            TEXT,
        );
        txt(
            ui,
            pos2(x, y + 58.),
            tr!(
                "GitLuneo connects directly to GitHub. No GitLuneo server is involved.",
                "GitLuneo communique directement avec GitHub, sans serveur intermédiaire."
            ),
            14.,
            MUTED,
        );
        txt(
            ui,
            pos2(x, y + 81.),
            tr!(
                "Windows stores your token. The local cache stores names and branches unencrypted.",
                "Jeton dans le coffre Windows. Noms et branches dans un cache local non chiffré."
            ),
            13.5,
            MUTED,
        );
        for (i, title, detail, sub) in [
            (
                0,
                tr!("Read only", "Lecture seule"),
                tr!(
                    "Repositories, history, PRs and Actions",
                    "Dépôts, historique, PR et Actions"
                ),
                tr!("No changes on GitHub", "Aucune écriture sur GitHub"),
            ),
            (
                1,
                tr!("Read and write", "Lecture et écriture"),
                tr!(
                    "Also allows pushes and merges",
                    "Ajoute les push et les fusions"
                ),
                tr!(
                    "Allows remote branch deletion",
                    "Permet de supprimer des branches"
                ),
            ),
        ] {
            let write = i == 1;
            let r = rect(x + i as f32 * (w / 2. + 6.), y + 108., w / 2. - 6., 102.);
            let action = hit(ui, r, ("access", i));
            if action.clicked() {
                self.choose_mode(write);
            }
            let active = self.write == write;
            let col = if write { GOLD } else { ACCENT };
            panel(
                ui,
                r,
                12.,
                if active {
                    tint(col, BG, 0.10)
                } else if action.hovered() {
                    RAISED
                } else {
                    PANEL
                },
            );
            if active {
                ui.painter()
                    .rect_stroke(r, 12., Stroke::new(1.3_f32, col), StrokeKind::Inside);
                icon(ui, r.right_top() + vec2(-24., 25.), ic::CHECK, 18., col);
            }
            bold(
                ui,
                r.left_top() + vec2(17., 25.),
                title,
                16.,
                if active { col } else { TEXT },
            );
            txt(ui, r.left_top() + vec2(17., 54.), detail, 13.5, MUTED);
            txt(ui, r.left_top() + vec2(17., 76.), sub, 13.5, MUTED);
        }
        bold(
            ui,
            pos2(x, y + 239.),
            tr!(
                "1   Choose your repositories on GitHub",
                "1   Choisis tes dépôts sur GitHub"
            ),
            16.,
            TEXT,
        );
        txt(
            ui,
            pos2(x, y + 264.),
            tr!(
                "Choose “Only select repositories”. The form suggests 90 days for one owner.",
                "Choisis « Only select repositories ». Durée proposée de 90 jours pour un propriétaire."
            ),
            13.,
            MUTED,
        );
        txt(
            ui,
            pos2(x, y + 285.),
            tr!(
                "Review the permissions, then click “Generate token”.",
                "Vérifie les droits préremplis puis clique sur « Generate token »."
            ),
            13.5,
            MUTED,
        );
        if button(
            ui,
            rect(x, y + 305., w, 39.),
            "create-token",
            if self.write {
                tr!(
                    "Create a read/write token on GitHub",
                    "Créer un jeton avec écriture sur GitHub"
                )
            } else {
                tr!(
                    "Create a read-only token on GitHub",
                    "Créer un jeton en lecture seule sur GitHub"
                )
            },
            ic::ARROW_SQUARE_OUT,
            false,
        ) {
            self.open(&auth::create_url(self.write));
        }
        bold(
            ui,
            pos2(x, y + 374.),
            tr!(
                "2   Copy your token and paste it here",
                "2   Copie ton jeton et colle-le ici"
            ),
            16.,
            TEXT,
        );
        txt(
            ui,
            pos2(x, y + 398.),
            tr!(
                "Never share your token. The permissions you approve on GitHub determine its access.",
                "Ne le partage jamais. Les droits réels du jeton sont ceux que tu valides sur GitHub."
            ),
            13.5,
            MUTED,
        );
        if let Some(value) = ui.input(|input| {
            input.events.iter().find_map(|e| {
                if let egui::Event::Paste(v) = e {
                    Some(v.clone())
                } else {
                    None
                }
            })
        }) {
            self.accept_paste(&value);
        }
        let ready = self.grant.is_some();
        let paste = rect(x, y + 419., if ready { w * 0.47 } else { w }, 42.);
        if button(
            ui,
            paste,
            "paste-token",
            if ready {
                tr!("Replace hidden token", "Remplacer le jeton masqué")
            } else {
                tr!(
                    "Paste my token   (Ctrl + V)",
                    "Coller mon jeton   (Ctrl + V)"
                )
            },
            ic::KEY,
            false,
        ) {
            ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
        }
        if ready
            && button(
                ui,
                rect(
                    paste.right() + 10.,
                    paste.top(),
                    area.right() - paste.right() - 10.,
                    42.,
                ),
                "use-token",
                if self.write {
                    tr!("Allow write access", "Autoriser l’écriture")
                } else {
                    tr!(
                        "Sign in with read-only access",
                        "Se connecter en lecture seule"
                    )
                },
                ic::GITHUB_LOGO,
                true,
            )
        {
            return self.grant.take();
        }
        if !self.problem.is_empty() {
            clip(ui, pos2(x, y + 483.), w, &self.problem, 13.5, GOLD, false);
        } else {
            center(
                ui,
                pos2(mid, y + 483.),
                if ready {
                    tr!(
                        "Token hidden. Remember to clear your clipboard.",
                        "Jeton masqué. Pense à vider ton presse-papiers."
                    )
                } else if connected {
                    tr!(
                        "This choice applies to the new token. The previous token stays valid on GitHub.",
                        "Ce choix s’applique au nouveau jeton. L’ancien reste valide sur GitHub."
                    )
                } else {
                    tr!(
                        "You can change your access later in Settings.",
                        "Tu peux changer d’avis plus tard dans les réglages."
                    )
                },
                13.,
                MUTED,
            );
        }
        if button(
            ui,
            rect(x, y + 511., 121., 35.),
            "privacy-back",
            tr!("Back", "Retour"),
            ic::ARROW_LEFT,
            false,
        ) || ui.input(|i| i.key_pressed(Key::Escape))
        {
            self.privacy = false;
            self.grant = None;
            self.write = false;
            self.problem.clear();
        }
        if button(
            ui,
            rect(
                if self.legacy { x + 132. } else { x + w - 175. },
                y + 511.,
                175.,
                35.,
            ),
            "open-tokens",
            tr!("Manage tokens", "Gérer mes jetons"),
            ic::ARROW_SQUARE_OUT,
            false,
        ) {
            self.open(auth::TOKENS);
        }
        if self.legacy
            && button(
                ui,
                rect(x + 318., y + 511., w - 318., 35.),
                "legacy",
                tr!(
                    "Revoke previous OAuth access",
                    "Révoquer l’ancien accès OAuth"
                ),
                ic::ARROW_SQUARE_OUT,
                false,
            )
        {
            self.open(auth::LEGACY);
        }
        if self.legacy {
            center(
                ui,
                pos2(mid, y + 570.),
                tr!(
                    "GitLuneo no longer uses the 0.4.1 login. Revoke its access on GitHub too.",
                    "L’accès 0.4.1 est désactivé ici. Révoque aussi GitLuneo sur GitHub."
                ),
                13.5,
                GOLD,
            );
        }
        None
    }

    pub fn load(work: &Workers) -> Self {
        Self {
            loading: !cfg!(test) && work.tx.send(Request::Accounts).is_ok(),
            ..Default::default()
        }
    }
    pub fn listed(&mut self, data: Result<Vec<String>, String>) {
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
            picker.legacy = !self.prefs.fine_grained && !self.snap.login.is_empty();
            self.accounts = Some(picker);
        }
    }

    pub(super) fn privacy(&mut self, revoke: bool) {
        if self.can_change_account() {
            let mut picker = Picker::privacy(
                &self.work,
                !self.prefs.fine_grained && !self.snap.login.is_empty(),
            );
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
        self.prefs.fine_grained = false;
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
                                "On GitHub, click “Revoke” for GitLuneo.",
                                "Sur GitHub, confirme « Revoke » pour GitLuneo."
                            )
                        } else {
                            tr!(
                                "On GitHub, click “Delete” next to your GitLuneo token.",
                                "Sur GitHub, supprime le jeton GitLuneo avec « Delete »."
                            )
                        },
                        15.,
                        TEXT,
                    );
                    center(
                        ui,
                        pos2(mid, y + 304.),
                        tr!(
                            "You must complete this last step on GitHub.",
                            "Cette dernière étape est indispensable."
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
                    submitted =
                        state.consent(ui, rect(bounds.center().x - 290., y, 580., 580.), connected);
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
                let info = if first {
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
                if choose.is_some() || state.connecting.is_some() {
                    ui.put(
                        rect(x + 217., y + 302., 26., 26.),
                        Spinner::new().size(22.).color(ACCENT),
                    );
                    center(
                        ui,
                        pos2(x + 230., y + 362.),
                        tr!("Syncing repositories…", "Synchronisation des dépôts…"),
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
                        tr!(
                            "GitHub accounts on this PC",
                            "Comptes GitHub disponibles sur ce PC"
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
                let label = if state.accounts.is_empty() {
                    tr!("Sign in to GitHub", "Se connecter à GitHub")
                } else {
                    tr!(
                        "Add an account or change permissions",
                        "Ajouter un compte ou modifier les droits"
                    )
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
                    state.problem.clear();
                    state.privacy = true;
                    ctx.request_repaint();
                }
                cursor += 50.;
                local = button(
                    ui,
                    rect(x, cursor, 460., 39.),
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
                cursor += 52.;
                if !first {
                    back = button(
                        ui,
                        rect(x + 160., cursor, 140., 30.),
                        "cancel-account",
                        tr!("Back", "Retour"),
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
                        tr!("Try again", "Réessayer"),
                        ic::ARROW_CLOCKWISE,
                        false,
                    ) {
                        *state = Picker::load(&self.work);
                    }
                } else {
                    let info = if connected {
                        tr!(
                            "Local folders and Git accounts stay on this PC.",
                            "Les dossiers locaux et les comptes de Git restent sur ce PC."
                        )
                    } else {
                        tr!(
                            "Read only by default. You choose which repositories to share.",
                            "Lecture seule par défaut. Tu choisis les dépôts accessibles."
                        )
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
        if let Some(lang) = picked {
            state.problem.clear();
            self.set_language(ctx, lang);
            return;
        }
        if let Some(grant) = submitted {
            if self.work.tx.send(Request::Connect(grant)).is_ok() {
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
                auth::LEGACY
            } else {
                auth::TOKENS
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
    fn replacing_mode_never_reuses_pasted_token() {
        let mut picker = Picker::default();
        assert!(!picker.write);
        picker.accept_paste(&format!("github_pat_{}", "x".repeat(55)));
        assert!(picker.grant.is_some());
        picker.choose_mode(true);
        assert!(picker.grant.is_none());
        picker.accept_paste("classic");
        assert!(picker.grant.is_none());
        assert!(!picker.problem.is_empty());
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
        prefs.fine_grained = true;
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
            assert!(a.accounts.is_none() && a.prefs.fine_grained);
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
