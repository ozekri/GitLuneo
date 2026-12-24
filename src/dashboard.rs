use super::*;
impl App {
    pub fn toggle_sidebar(&mut self) {
        self.prefs.compact = !self.prefs.compact;
        self.save_settings();
    }
    pub fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        fill(ui, r, 0., SIDE);
        rule(ui, r.right_top(), r.right_bottom());
        ui.painter().image(
            self.logo.id(),
            rect(17., 16., 38., 38.),
            rect(0., 0., 1., 1.),
            C::WHITE,
        );
        let w = r.width();
        let compact = w < 100.;
        if !compact {
            bold(ui, pos2(61., 35.), "GitLuneo", 20., TEXT);
            txt(
                ui,
                pos2(25., 94.),
                tr!("Workspace", "Espace de travail"),
                13.,
                DIM,
            );
        }
        let toggle = if compact {
            rect(18., 72., 34., 32.)
        } else {
            rect(w - 42., 19., 30., 32.)
        };
        if tool(
            ui,
            toggle,
            "collapse",
            if compact {
                ic::CARET_DOUBLE_RIGHT
            } else {
                ic::SIDEBAR_SIMPLE
            },
            if compact {
                tr!("Expand   Ctrl+B", "Développer   Ctrl+B")
            } else {
                tr!("Collapse   Ctrl+B", "Replier   Ctrl+B")
            },
            MUTED,
        ) {
            self.toggle_sidebar();
        }
        for (i, (page, ico, label)) in [
            (Page::Home, ic::STACK, tr!("My repositories", "Mes dépôts")),
            (Page::GraphIndex, ic::GIT_FORK, tr!("Graph", "Graphe")),
            (Page::Activity, ic::PULSE, tr!("Activity", "Activité")),
        ]
        .iter()
        .enumerate()
        {
            let area = rect(12., 116. + i as f32 * 45., w - 24., 40.);
            let active =
                self.page == *page || *page == Page::GraphIndex && self.page == Page::Graph;
            let response = hit(ui, area, ("nav", i));
            if response.clicked() {
                self.page = *page;
                self.filter = Filter::All;
                self.query.clear();
            }
            let color = if active {
                ACCENT
            } else {
                tint(TEXT, MUTED, hover(&response))
            };
            surface(ui, &response, area, active, SIDE);
            let y = area.center().y;
            icon(ui, pos2(34., y), ico, 20., color);
            if compact {
                response.on_hover_text(*label);
                continue;
            }
            if active {
                bold(ui, pos2(56., y), label, 14., TEXT);
            } else {
                txt(ui, pos2(56., y), label, 14.5, color);
            }
        }
        separator(ui, pos2(22., 263.), pos2(w - 22., 263.));
        if !compact {
            let fav = self.repos.iter().any(|r| self.prefs.stars.contains(&r.key));
            let mut quick: Vec<_> = self
                .repos
                .iter()
                .filter(|r| !fav || self.prefs.stars.contains(&r.key))
                .take(8)
                .collect();
            let reserved = if self.updates.banner() { 542. } else { 468. };
            quick.truncate(((r.height() - reserved) / 38.).max(1.) as usize);
            txt(
                ui,
                pos2(25., 293.),
                if fav {
                    tr!("Favorites", "Favoris")
                } else {
                    tr!("Recent", "Récents")
                },
                13.,
                DIM,
            );
            let mut selected = None;
            for (i, repo) in quick.iter().enumerate() {
                let row = rect(12., 308. + i as f32 * 38., w - 24., 36.);
                let response = hit(ui, row, ("quick", i)).on_hover_text(repo.full());
                if response.clicked() {
                    selected = Some(repo.key.clone());
                }
                let active =
                    matches!(self.page, Page::Detail | Page::Graph) && self.selection == repo.key;
                surface(ui, &response, row, active, SIDE);
                let y = row.center().y;
                icon(
                    ui,
                    pos2(34., y),
                    if fav { ic::STAR } else { ic::FOLDER },
                    17.,
                    if active { ACCENT } else { DIM },
                );
                clip(
                    ui,
                    pos2(56., y),
                    w - 72.,
                    &repo.name,
                    14.,
                    if active { TEXT } else { MUTED },
                    false,
                );
            }
            if let Some(key) = selected {
                self.open_repository(key);
            }
        }
        self.updates.sidebar(ui, r);
        let settings = rect(12., r.bottom() - 130., w - 24., 42.);
        let resp = hit(ui, settings, "settings");
        if resp.clicked() {
            self.page = Page::Settings;
        }
        let active = matches!(self.page, Page::Settings | Page::Notifications);
        surface(ui, &resp, settings, active, SIDE);
        let color = if active { ACCENT } else { MUTED };
        icon(ui, pos2(34., settings.center().y), ic::GEAR_SIX, 20., color);
        if !compact {
            txt(
                ui,
                pos2(56., settings.center().y),
                tr!("Settings", "Réglages"),
                14.5,
                color,
            );
        } else {
            resp.on_hover_text(tr!("Settings", "Réglages"));
        }
        rule(
            ui,
            pos2(18., r.bottom() - 75.),
            pos2(w - 18., r.bottom() - 75.),
        );
        let y = r.bottom() - 38.;
        if compact {
            ui.painter().circle_filled(pos2(35., y), 18., TINT);
            icon(ui, pos2(35., y), ic::GITHUB_LOGO, 22., ACCENT);
            let (status, color) = self.status();
            ui.painter().circle_filled(pos2(49., y + 11.), 4., color);
            if hit(ui, rect(10., y - 25., 50., 50.), "account")
                .on_hover_text(format!("{}   {status}", self.snap.login))
                .clicked()
            {
                self.page = Page::Settings;
            }
            return;
        }
        ui.painter().circle_filled(pos2(38., y), 18., RAISED);
        icon(ui, pos2(38., y), ic::GITHUB_LOGO, 23., TEXT);
        let login = &self.snap.login;
        clip(
            ui,
            pos2(67., y - 10.),
            w - 77.,
            if login.is_empty() { "GitHub" } else { login },
            15.,
            TEXT,
            true,
        );
        let (label, col) = self.status();
        txt(ui, pos2(67., y + 11.), label, 12.5, col);
        if hit(ui, rect(10., y - 30., w - 20., 60.), "account").clicked() {
            self.page = Page::Settings;
        }
    }
    pub fn status(&self) -> (&'static str, C) {
        if self.snap.login.is_empty() && self.prefs.offline {
            (tr!("Local mode", "Mode local"), DIM)
        } else if self.prefs.offline {
            (tr!("Paused", "En pause"), DIM)
        } else if self.refresh.busy {
            (tr!("Syncing", "Synchronisation"), BLUE)
        } else if !self.warning.is_empty() {
            (tr!("Review", "À vérifier"), GOLD)
        } else if self.snap.login.is_empty() {
            (tr!("Signed out", "Non connecté"), DIM)
        } else {
            (tr!("Connected", "Connecté"), MINT)
        }
    }
    pub fn top(&mut self, ui: &mut Ui, r: Rect) {
        let home = self.page == Page::Home;
        let gap = if r.width() > 900. { 32. } else { 22. };
        let right = r.right() - gap;
        let sync = rect(right - if home { 235. } else { 36. }, 17., 36., 36.);
        let bell = sync.translate(vec2(-42., 0.));
        let fields = bell.left() - r.left() - gap;
        let show_time = fields > 555.;
        let search = rect(
            r.left() + gap,
            17.,
            (fields - if show_time { 225. } else { 14. }).min(426.),
            36.,
        );
        if home
            && button(
                ui,
                rect(right - 185., 17., 185., 36.),
                "folder",
                tr!("Add folder", "Ajouter un dossier"),
                ic::FOLDER_PLUS,
                true,
            )
        {
            self.work.choose();
        }
        let focus = ui.memory(|m| m.has_focus(Id::new("search")));
        panel(ui, search, 9., PANEL);
        if focus {
            ui.painter()
                .rect_stroke(search, 9., Stroke::new(1_f32, ACCENT), StrokeKind::Inside);
        }
        icon(
            ui,
            search.left_center() + vec2(20., 0.),
            ic::MAGNIFYING_GLASS,
            19.,
            MUTED,
        );
        let edit = rect(
            search.left() + 38.,
            search.top() + 4.,
            search.width() - 101.,
            28.,
        );
        let res = ui.put(
            edit,
            TextEdit::singleline(&mut self.query)
                .id(Id::new("search"))
                .hint_text(if search.width() > 365. {
                    tr!(
                        "Find a repository or branch",
                        "Rechercher un dépôt ou une branche"
                    )
                } else {
                    tr!("Search…", "Rechercher…")
                })
                .font(font(14., false))
                .frame(false)
                .vertical_align(Align::Center),
        );
        if res.changed() && self.page != Page::GraphIndex {
            self.page = Page::Home;
        }
        if res.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(&first) = self.visible().first()
        {
            self.open_repository(self.repos[first].key.clone());
        }
        if self.query.is_empty() {
            let hotkey = rect(search.right() - 58., 24., 49., 22.);
            fill(ui, hotkey, 5., RAISED);
            center(ui, hotkey.center(), "Ctrl K", 12., MUTED);
        } else if tool(
            ui,
            rect(search.right() - 33., 20., 28., 28.),
            "clear",
            ic::X,
            tr!("Clear", "Effacer"),
            DIM,
        ) {
            self.query.clear();
        }
        if tool(
            ui,
            sync,
            "sync",
            ic::ARROW_CLOCKWISE,
            tr!("Sync", "Synchroniser"),
            MUTED,
        ) {
            self.refresh_local();
            self.sync();
        }
        let unread = self.inbox.unread();
        let symbol = if unread > 0 {
            ic::BELL_RINGING
        } else {
            ic::BELL
        };
        let help = match unread {
            0 => tr!("Mini dashboard", "Mini-tableau de bord").to_owned(),
            1 => tr!(
                "Mini dashboard   1 unread",
                "Mini-tableau de bord   1 notification non lue"
            )
            .to_owned(),
            _ => tr_format!(
                "Mini dashboard   {unread} unread",
                "Mini-tableau de bord   {unread} notifications non lues"
            ),
        };
        if unread > 0 {
            fill(ui, bell, 8., TINT);
        }
        if tool(
            ui,
            bell,
            "mini",
            symbol,
            &help,
            if unread > 0 { ACCENT } else { MUTED },
        ) {
            self.inbox.open_mini = true;
        }
        let label = if self.prefs.offline && self.snap.login.is_empty() {
            tr!("Local mode", "Mode local").to_owned()
        } else if self.prefs.offline {
            tr!("GitHub paused", "GitHub en pause").to_owned()
        } else if self.refresh.busy {
            tr!("Syncing…", "Synchronisation…").into()
        } else if self.snap.synced == 0 {
            tr!("Waiting for GitHub", "En attente de GitHub").into()
        } else {
            tr_format!(
                "Last sync {}",
                "Dernière synchro {}",
                age(self.snap.synced).to_lowercase()
            )
        };
        if show_time {
            ui.painter().text(
                bell.left_center() - vec2(6., 0.),
                Align2::RIGHT_CENTER,
                label,
                font(12.5, false),
                DIM,
            );
        } else {
            ui.interact(sync, ui.id().with("last-sync"), Sense::hover())
                .on_hover_text(label);
        }
    }

    fn stats(&mut self, ui: &Ui, r: Rect) {
        let repos = &self.repos;
        let cloud = self.snap.remotes.len();
        let private = self.snap.remotes.iter().filter(|r| r.private).count();
        let pc = repos.iter().filter(|r| r.on_pc()).count();
        let branches = repos.iter().map(|r| r.branch_count).sum();
        let prs = self.snap.remotes.iter().map(|r| r.prs as usize).sum();
        let with_pr = self.snap.remotes.iter().filter(|r| r.prs > 0).count();
        let local = self.snap.locals.len();
        let w = r.width() / 4.;
        let mut clicked = None;
        for (i, (label, value, ico, detail, tip, filter)) in [
            (
                tr!("On GitHub", "Sur GitHub"),
                cloud,
                ic::GITHUB_LOGO,
                if private == 1 {
                    tr!("1 private", "1 privé").to_owned()
                } else {
                    tr_format!("{private} private", "{private} privés")
                },
                tr!("Show GitHub repositories", "Afficher les dépôts GitHub"),
                Some(Filter::Cloud),
            ),
            (
                tr!("On this PC", "Sur ce PC"),
                pc,
                ic::DESKTOP,
                if local == 1 {
                    tr!("1 local copy", "1 copie locale").to_owned()
                } else {
                    tr_format!("{local} local copies", "{local} copies locales")
                },
                tr!(
                    "Show repositories on this PC",
                    "Afficher les dépôts présents sur ce PC"
                ),
                Some(Filter::Local),
            ),
            (
                "Branches",
                branches,
                ic::GIT_BRANCH,
                tr!("View graph", "Voir le graphe").to_owned(),
                tr!(
                    "Compare local and remote branches",
                    "Comparer les branches locales et distantes"
                ),
                None,
            ),
            (
                "Pull requests",
                prs,
                ic::GIT_PULL_REQUEST,
                if with_pr == 1 {
                    tr!("1 repository", "1 dépôt concerné").to_owned()
                } else {
                    tr_format!("{with_pr} repositories", "{with_pr} dépôts concernés")
                },
                tr!(
                    "Show repositories with open PRs",
                    "Afficher les dépôts avec des PR ouvertes"
                ),
                Some(Filter::Pulls),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let card = rect(r.left() + i as f32 * w, r.top(), w - 6., r.height());
            let response = hit(ui, card, ("metric", i)).on_hover_text(format!("{detail}\n{tip}"));
            if response.clicked() {
                clicked = Some(filter);
            }
            let active = filter == Some(self.filter);
            let light = hover(&response);
            let x = card.left() + 10.;
            let color = if active {
                ACCENT
            } else {
                tint(ACCENT, MUTED, light)
            };
            let y = card.top() + 19.;
            icon(
                ui,
                pos2(x + 9., y),
                if response.hovered() {
                    ic::ARROW_UP_RIGHT
                } else {
                    ico
                },
                17.,
                color,
            );
            txt(ui, pos2(x + 24., y), label, 13., color);
            bold(
                ui,
                pos2(x, y + 36.),
                &value.to_string(),
                27.,
                if active {
                    ACCENT
                } else {
                    tint(ACCENT, TEXT, light)
                },
            );
        }
        match clicked {
            Some(Some(f)) => {
                self.filter = if self.filter == f { Filter::All } else { f };
                self.query.clear();
            }
            Some(None) => {
                self.page = Page::GraphIndex;
                self.query.clear();
                self.filter = Filter::All;
            }
            _ => {}
        }
    }

    pub fn filters(&mut self, ui: &Ui, r: Rect) {
        let mut x = r.left();
        for (filter, label, width) in [
            (Filter::All, tr!("All", "Tous"), 55.),
            (Filter::Cloud, "GitHub", 70.),
            (Filter::Local, tr!("On this PC", "Sur ce PC"), 88.),
            (Filter::Attention, tr!("Review", "À vérifier"), 85.),
            (Filter::Stars, tr!("Favorites", "Favoris"), 72.),
            (Filter::Pulls, "PR", 45.),
        ] {
            let area = rect(x, r.top(), width, 32.);
            let resp = hit(ui, area, ("filter", filter));
            if resp.clicked() {
                self.filter = filter;
            }
            let active = self.filter == filter;
            let text = if active {
                TEXT
            } else {
                tint(TEXT, MUTED, hover(&resp))
            };
            if active {
                center(ui, area.center(), label, 13.5, text);
                underline(ui, "repo-filter", r.left(), area.shrink2(vec2(8., -6.)));
            } else {
                ui.painter().text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font(14., false),
                    text,
                );
            }
            x += width + 3.;
        }
        let area = rect(r.right() - 154., r.top(), 154., 32.);
        let sort = hit(ui, area, "sort").on_hover_text(tr!("Change sort order", "Changer le tri"));
        surface(ui, &sort, area, false, BG);
        icon(
            ui,
            area.left_center() + vec2(15., 0.),
            ic::ARROWS_DOWN_UP,
            16.,
            MUTED,
        );
        txt(
            ui,
            area.left_center() + vec2(31., 0.),
            if self.sort_alpha {
                tr!("Name A to Z", "Nom de A à Z")
            } else {
                tr!("Recent activity", "Activité récente")
            },
            13.5,
            MUTED,
        );
        if sort.clicked() {
            self.sort_alpha = !self.sort_alpha;
        }
    }

    pub fn home(&mut self, ui: &mut Ui, r: Rect) {
        let x = r.left();
        let y = r.top();
        let w = r.width();
        let stats = (w * 0.57).clamp(508., 652.);
        if w - stats > 140. {
            landscape::draw(
                ui,
                &self.landscape,
                rect(x + stats - 26., y - 17., w - stats + 38., 188.),
            );
        }
        bold(
            ui,
            pos2(x, y + 26.),
            tr!("My repositories", "Mes dépôts"),
            31.,
            TEXT,
        );
        self.stats(ui, rect(x - 9., y + 64., stats, 81.));
        self.filters(ui, rect(x, y + 177., w, 32.));
        let table = rect(x, y + 223., w, r.height() - 223.);
        self.repository_table(ui, table);
    }
    pub fn repository_table(&mut self, ui: &mut Ui, table: Rect) {
        let v = self.visible();
        let x = table.left();
        let w = table.width();
        let graph = self.page == Page::GraphIndex;
        rule(ui, table.left_top(), table.right_top());
        let head = table.top() + 21.;
        let src = x + w * 0.484;
        let count = x + w * 0.64;
        let date = x + w * 0.773;
        for (p, s) in [
            (
                x + 12.,
                tr_format!("Repositories   {}", "Dépôts   {}", v.len()),
            ),
            (src, "Source".into()),
            (
                count,
                if graph {
                    tr!("Refs", "Références")
                } else {
                    "Branches"
                }
                .into(),
            ),
            (date, tr!("Activity", "Activité").into()),
        ] {
            txt(ui, pos2(p, head), &s, 13., DIM);
        }
        separator(ui, pos2(x, head + 20.), pos2(table.right(), head + 20.));
        let area = Rect::from_min_max(pos2(x + 1., head + 21.), table.max - vec2(1., 6.));
        if v.is_empty() {
            if self.refresh.busy && self.repos.is_empty() {
                empty(
                    ui,
                    area,
                    ic::CLOUD_ARROW_DOWN,
                    tr!("Loading from GitHub…", "Lecture de GitHub…"),
                    tr!(
                        "You can add a local folder now.",
                        "Tu peux déjà ajouter un dossier local."
                    ),
                );
            } else if self.repos.is_empty() {
                empty(
                    ui,
                    area,
                    ic::FOLDER_PLUS,
                    tr!("No repositories yet", "Aucun dépôt"),
                    tr!(
                        "Add a folder or connect GitHub in Settings.",
                        "Ajoute un dossier ou connecte GitHub dans les réglages."
                    ),
                );
            } else {
                empty(
                    ui,
                    area,
                    ic::MAGNIFYING_GLASS,
                    tr!("No results", "Aucun résultat"),
                    tr!(
                        "Try a different filter or search.",
                        "Essaie un autre filtre ou une autre recherche."
                    ),
                );
            }
            return;
        }
        let mut go = None;
        let mut favorite = None;
        rows(
            ui,
            area,
            ("repos", graph, self.filter, &self.query, self.sort_alpha),
            if graph { 56. } else { 66. },
            v.len(),
            |ui, i, row| {
                let repo = &self.repos[v[i]];
                let a = if graph {
                    row
                } else {
                    Rect::from_min_max(row.min, row.max - vec2(45., 0.))
                };
                let res = hit(ui, a, ("open", &repo.key)).on_hover_text(repo.full());
                surface(ui, &res, row, false, BG);
                if res.clicked() {
                    go = Some(repo.key.clone());
                }
                let cy = row.center().y;
                let remote = repo.remote.as_ref();
                let color = remote.map_or(MINT, |r| language(&r.color));
                let tile = rect(x + 10., cy - 18., 36., 36.);
                let color = tint(TEXT, color, 0.2);
                fill(ui, tile, 10., tint(color, BG, 0.10));
                icon(
                    ui,
                    tile.center(),
                    if graph {
                        ic::GIT_BRANCH
                    } else if remote.is_some_and(|r| r.fork) {
                        ic::GIT_FORK
                    } else {
                        ic::BOOK_BOOKMARK
                    },
                    19.,
                    color,
                );
                let label = x + 59.;
                let limit = src - label - 38.;
                clip(
                    ui,
                    pos2(label, cy - 10.),
                    limit,
                    &repo.name,
                    15.,
                    TEXT,
                    true,
                );
                if remote.is_some_and(|r| r.private) {
                    let width = ui
                        .painter()
                        .layout_no_wrap(repo.name.clone(), font(15., true), TEXT)
                        .size()
                        .x;
                    icon(
                        ui,
                        pos2(label + width.min(limit) + 13., cy - 9.),
                        ic::LOCK_SIMPLE,
                        14.,
                        DIM,
                    );
                }
                let sub = if let Some(r) = remote {
                    let mut s = repo.owner.clone();
                    if !r.language.is_empty() {
                        s.push_str("   ");
                        s.push_str(&r.language);
                    }
                    if r.archived {
                        s.push_str(tr!("   Archived", "   Archivé"));
                    }
                    s
                } else {
                    repo.copies[0].path.display().to_string()
                };
                clip(
                    ui,
                    pos2(label, cy + 12.),
                    limit + 18.,
                    &sub,
                    12.5,
                    DIM,
                    false,
                );
                if remote.is_some() {
                    icon(ui, pos2(src + 10., cy), ic::GITHUB_LOGO, 20., MUTED);
                }
                if repo.on_pc() {
                    icon(
                        ui,
                        pos2(src + if remote.is_some() { 39. } else { 10. }, cy),
                        ic::DESKTOP,
                        19.,
                        MINT,
                    );
                }
                if repo.attention {
                    icon(ui, pos2(src + 64., cy), ic::WARNING_CIRCLE, 15., GOLD);
                }
                icon(ui, pos2(count + 8., cy), ic::GIT_BRANCH, 17., DIM);
                txt(
                    ui,
                    pos2(count + 25., cy),
                    &if graph {
                        repo.reference_count(0)
                    } else {
                        repo.branch_count
                    }
                    .to_string(),
                    14.,
                    TEXT,
                );
                clip(
                    ui,
                    pos2(date, cy),
                    row.right() - date - 46.,
                    &age(repo.updated),
                    13.5,
                    MUTED,
                    false,
                );
                let star = self.prefs.stars.contains(&repo.key);
                if graph {
                    icon(
                        ui,
                        row.right_center() - vec2(25., 0.),
                        ic::CARET_RIGHT,
                        16.,
                        if res.hovered() { ACCENT } else { DIM },
                    );
                } else if tool(
                    ui,
                    rect(row.right() - 40., cy - 16., 32., 32.),
                    ("fav", &repo.key),
                    ic::STAR,
                    if star {
                        tr!("Remove from favorites", "Retirer des favoris")
                    } else {
                        tr!("Add to favorites", "Ajouter aux favoris")
                    },
                    if star {
                        GOLD
                    } else if row.contains(ui.input(|i| i.pointer.hover_pos().unwrap_or_default()))
                    {
                        MUTED
                    } else {
                        LINE
                    },
                ) {
                    favorite = Some(repo.key.clone());
                }
                if i + 1 < v.len() {
                    separator(
                        ui,
                        row.left_bottom() + vec2(16., 0.),
                        row.right_bottom() - vec2(16., 0.),
                    );
                }
            },
        );
        if let Some(k) = go {
            self.open_repository(k);
            if !graph && self.filter == Filter::Pulls {
                self.tab = Tab::Checks(CheckList::Pulls);
                self.load_checks();
            }
        }
        if let Some(k) = favorite {
            self.favorite(k);
        }
    }
}
