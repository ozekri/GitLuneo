use super::*;

impl Picker {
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
}

impl App {
    pub(crate) fn account_screen(&mut self, ctx: &Context) {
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
                let enabled = state.write;
                self.set_write_access(enabled);
            }
            self.accounts = None;
        } else if let Some(method) = submitted {
            let flow = auth::SignIn::new(method);
            if self.work.tx.send(Request::Connect(flow.clone())).is_ok() {
                state.flow = Some(flow);
                state.connecting = Some(String::new());
                self.refresh.busy = true;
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
                self.refresh.busy = true;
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
