use super::*;
use gitluneo::history::Source;
pub fn state(s: &State) -> (String, C) {
    match s {
        State::Cloud => (tr!("GitHub only", "GitHub seul").into(), BLUE),
        State::Local => (tr!("Local only", "Locale seule").into(), GOLD),
        State::Equal => (tr!("In sync", "Synchronisée").into(), MINT),
        State::Different => (tr!("Compare", "Écart à préciser").into(), GOLD),
        State::Unconfirmed => (tr!("Unverified", "Non vérifiée").into(), MUTED),
        State::Delta(a, b) => match (a, b) {
            (0, 0) => (tr!("In sync", "Synchronisée").into(), MINT),
            (_, 0) => (tr_format!("↑ {a} ahead", "↑ {a} en avance"), GOLD),
            (0, _) => (tr_format!("↓ {b} behind", "↓ {b} en retard"), BLUE),
            _ => (format!("↑ {a}   ↓ {b}"), GOLD),
        },
    }
}

impl App {
    pub fn detail(&mut self, ui: &mut Ui, r: Rect) {
        let Some(repo) = self.current().cloned() else {
            self.page = Page::Home;
            return;
        };
        let x = r.left();
        let y = r.top();
        let w = r.width();
        if tool(
            ui,
            rect(x, y + 3., 34., 34.),
            "back",
            ic::ARROW_LEFT,
            tr!("Back   Esc", "Retour   Échap"),
            TEXT,
        ) {
            self.back_from_detail();
            return;
        }
        let local = repo.copies.get(self.copy);
        let remote = repo.remote.as_ref();
        let mut end = r.right();
        if (local.is_some() || remote.is_some_and(|g| !g.heads.is_empty()))
            && (self.tab != Tab::History || self.tracked_available())
        {
            end -= 167.;
            if button(
                ui,
                rect(end, y + 1., 167., 36.),
                "ide",
                tr!("Open in IDE", "Ouvrir dans l’IDE"),
                ic::CODE,
                true,
            ) {
                let want = if self.tab == Tab::History && self.tracked.is_some() {
                    Some((self.branch_name().to_owned(), !self.tracks_local()))
                } else {
                    None
                };
                self.ide(&repo, want.as_ref().map(|(n, b)| (n.as_str(), *b)));
            }
            end -= 8.;
        }
        if let Some(remote) = remote {
            end -= 36.;
            if tool(
                ui,
                rect(end, y + 1., 36., 36.),
                "github",
                ic::GITHUB_LOGO,
                tr!("View on GitHub", "Afficher sur GitHub"),
                MUTED,
            ) {
                self.open(format!("https://github.com/{}", remote.full));
            }
            end -= 4.;
        }
        if let Some(l) = local {
            end -= 36.;
            if tool(
                ui,
                rect(end, y + 1., 36., 36.),
                "folder",
                ic::FOLDER_OPEN,
                tr!("Open folder", "Ouvrir le dossier"),
                MUTED,
            ) {
                self.open(l.path.display().to_string());
            }
            end -= 4.;
        }
        if tool(
            ui,
            rect(end - 35., y + 3., 32., 32.),
            "star",
            ic::STAR,
            tr!("Favorite", "Favori"),
            if self.prefs.stars.contains(&repo.key) {
                GOLD
            } else {
                MUTED
            },
        ) {
            self.favorite(repo.key.clone());
        }
        clip(
            ui,
            pos2(x + 45., y + 18.),
            end - 90. - x,
            repo.full(),
            24.,
            TEXT,
            true,
        );
        let subtitle = local.map_or_else(
            || {
                tr!(
                    "Available on GitHub. No copy found in tracked folders",
                    "Disponible sur GitHub, aucune copie détectée dans les dossiers suivis"
                )
                .into()
            },
            |l| l.path.display().to_string(),
        );
        clip(
            ui,
            pos2(x + 45., y + 55.),
            w - 192.,
            &subtitle,
            13.,
            DIM,
            false,
        );
        if repo.copies.len() <= 1
            && remote.is_some()
            && !self.prefs.offline
            && self.warning.is_empty()
            && ui.input(|i| i.focused)
        {
            badge(
                ui,
                pos2(r.right() - 122., y + 60.),
                if self.refresh.focusing {
                    tr!("Refreshing…", "Actualisation…")
                } else {
                    tr!("Every 30 s", "Suivi 30 s")
                },
                MINT,
            );
        }
        if repo.copies.len() > 1
            && button(
                ui,
                rect(r.right() - 137., y + 44., 137., 32.),
                "copy",
                &tr_format!(
                    "Copy {} / {}",
                    "Copie {} / {}",
                    self.copy + 1,
                    repo.copies.len()
                ),
                ic::ARROWS_CLOCKWISE,
                false,
            )
        {
            self.copy = (self.copy + 1) % repo.copies.len();
            self.compare();
            self.tab = Tab::Branches;
            self.explorer = Default::default();
            self.tracked = None;
            return;
        }
        let mut u = x;
        for (page, label, ico, width) in [
            (Tab::Branches, "Branches", ic::GIT_BRANCH, 131.),
            (
                Tab::History,
                tr!("History", "Historique"),
                ic::GIT_COMMIT,
                140.,
            ),
            (
                Tab::Checks(CheckList::Pulls),
                tr!("PRs", "PR"),
                ic::GIT_PULL_REQUEST,
                84.,
            ),
            (Tab::Checks(CheckList::Actions), "Actions", ic::PULSE, 112.),
        ] {
            if matches!(page, Tab::Checks(_)) && remote.is_none() {
                continue;
            }
            let b = rect(u, y + 89., width, 42.);
            let active = self.tab == page;
            let response = hit(ui, b, ("tab", page));
            if response.clicked() && (!active || matches!(page, Tab::Checks(_))) {
                self.tab = page;
                match page {
                    Tab::Checks(_) => self.load_checks(),
                    Tab::History => self.resume_branch(&repo),
                    Tab::Branches => {}
                }
            }
            let color = if active {
                ACCENT
            } else {
                tint(TEXT, MUTED, hover(&response))
            };
            icon(ui, b.left_center() + vec2(15., 0.), ico, 18., color);
            txt(
                ui,
                b.left_center() + vec2(33., 0.),
                label,
                14.5,
                if active { TEXT } else { color },
            );
            if active {
                underline(ui, "detail-tabs", x, rect(u, y + 89., width - 18., 43.));
            }
            u += width;
        }
        let graph = rect(r.right() - 151., y + 90., 151., 34.);
        if button(
            ui,
            graph,
            "open-graph",
            tr!("View graph", "Voir le graphe"),
            ic::GIT_FORK,
            false,
        ) {
            self.show_graph(&repo, Page::Detail, None);
            return;
        }
        rule(ui, pos2(x, y + 132.), pos2(r.right(), y + 132.));
        let body = rect(x, y + 154., w, r.height() - 154.);
        match self.tab {
            Tab::Branches => self.branches(ui, body, &repo),
            Tab::History => self.timeline(ui, body, &repo),
            Tab::Checks(list) => self.check_rows(ui, body, list),
        }
    }
    fn branches(&mut self, ui: &mut Ui, r: Rect, repo: &Repo) {
        let x = r.left();
        let y = r.top();
        let w = r.width();
        let field = rect(x, y, ((w - 318.) * 0.91).min(375.), 36.);
        panel(ui, field, 8., PANEL);
        icon(
            ui,
            field.left_center() + vec2(18., 0.),
            ic::MAGNIFYING_GLASS,
            17.,
            DIM,
        );
        ui.put(
            Rect::from_min_max(field.min + vec2(33., 5.), field.max - vec2(8., 4.)),
            TextEdit::singleline(&mut self.branch_query)
                .frame(false)
                .font(font(14., false))
                .hint_text(tr!("Filter branches", "Filtrer les branches")),
        );
        if let Some(l) = repo.copies.get(self.copy) {
            let label = match l.modified {
                Some(0) => tr!("Clean tree", "Dossier propre").into(),
                Some(1) => tr!("1 change", "1 modif. locale").into(),
                Some(n) => tr_format!("{n} changes", "{n} modif. locales"),
                None => tr!("Unknown", "État inconnu").into(),
            };
            badge(
                ui,
                pos2(r.right() - 300., y + 18.),
                &label,
                if l.modified == Some(0) { MINT } else { GOLD },
            );
            if !l.heads.is_empty()
                && self.running.is_none()
                && button(
                    ui,
                    rect(r.right() - 163., y, 163., 36.),
                    "new",
                    tr!("Local branch", "Branche locale"),
                    ic::PLUS,
                    false,
                )
                && let Some((name, id)) = l
                    .heads
                    .get_key_value(&l.branch)
                    .or_else(|| l.heads.first_key_value())
            {
                self.new_branch = Some((String::new(), name.clone(), id.clone()));
            }
        }
        let name = self.branch_query.trim().to_lowercase();
        let branches = self.current_branches.clone();
        let remote_name = |b: &Branch| {
            b.remote
                .as_ref()
                .map(|oid| Source::server(b.tracking.as_ref(), oid).label(&b.name))
        };
        let v: Vec<_> = branches
            .iter()
            .filter(|b| {
                name.is_empty()
                    || b.name.to_lowercase().contains(&name)
                    || ((b.tracking.is_some() || b.remote.is_some())
                        && Source::Tracking
                            .label(&b.name)
                            .to_lowercase()
                            .contains(&name))
                    || (b.tracking.is_some()
                        && remote_name(b).is_some_and(|label| label.to_lowercase().contains(&name)))
            })
            .collect();
        let list = rect(x, y + 54., w, r.height() - 54.);
        rule(ui, list.left_top(), list.right_top());
        if v.is_empty() {
            empty(
                ui,
                list,
                ic::GIT_BRANCH,
                tr!("No branches", "Aucune branche"),
                tr!(
                    "Check your filter or create the first commit in Git.",
                    "Vérifie le filtre ou crée un premier commit dans Git."
                ),
            );
            return;
        }
        let head = list.top() + 21.;
        let pc = x + w * 0.405;
        let cloud = x + w * 0.548;
        let status = x + w * 0.69;
        for (p, s) in [
            (x + 20., format!("Branches   {}", v.len())),
            (pc, tr!("Local", "Locale").into()),
            (cloud, "GitHub".into()),
            (status, tr!("Status", "État").into()),
            (r.right() - 63., "Actions".into()),
        ] {
            txt(ui, pos2(p, head), &s, 13., DIM);
        }
        separator(ui, pos2(x, head + 20.), pos2(r.right(), head + 20.));
        let area = Rect::from_min_max(pos2(x + 1., head + 21.), list.max - vec2(1., 6.));
        let mut action = None;
        let mut open_origin = None;
        let mut manage = None;
        let mut compare = None;
        rows(
            ui,
            area,
            ("branches", &repo.key, self.copy, &name),
            61.,
            v.len(),
            |ui, i, row| {
                let b = v[i];
                let cy = row.center().y;
                let active = repo
                    .copies
                    .get(self.copy)
                    .is_some_and(|l| l.branch == b.name);
                let default = repo
                    .remote
                    .as_ref()
                    .is_some_and(|g| g.default_branch == b.name);
                let remote = remote_name(b);
                let origin = Source::Tracking.label(&b.name);
                let secondary_origin = b.tracking.is_some() && !b.tracking_only()
                    || b.local.is_some() && remote.is_some();
                let primary = if b.local.is_some() {
                    &b.name
                } else {
                    remote.as_ref().unwrap_or(&origin)
                };
                let both = secondary_origin || b.tracking_only();
                let last = if secondary_origin {
                    cy + 2.
                } else {
                    row.bottom()
                };
                let response = hit(
                    ui,
                    Rect::from_min_max(row.min, pos2(pc - 6., last)),
                    ("branch", i),
                )
                .on_hover_text(tr_format!(
                    "{primary}   View history",
                    "{primary}   Voir l’historique"
                ));
                surface(ui, &response, row, false, BG);
                if response.clicked() {
                    action = Some((i, b.local.is_some()));
                }
                icon(
                    ui,
                    pos2(x + 27., cy),
                    if b.local.is_some() {
                        ic::GIT_BRANCH
                    } else {
                        ic::CLOUD
                    },
                    20.,
                    if active { ACCENT } else { DIM },
                );
                let tag = if active {
                    "HEAD"
                } else if default {
                    tr!("Default", "Défaut")
                } else {
                    ""
                };
                let max = pc - x - if tag.is_empty() { 62. } else { 128. };
                let top = cy - if both { 10. } else { 0. };
                clip(
                    ui,
                    pos2(x + 49., top),
                    max,
                    primary,
                    15.,
                    if response.hovered() { ACCENT } else { TEXT },
                    active,
                );
                if !tag.is_empty() {
                    let width = ui
                        .painter()
                        .layout_no_wrap(primary.clone(), font(15., active), TEXT)
                        .size()
                        .x
                        .min(max);
                    let tag_rect = rect(x + 59. + width, top - 9., 47., 19.);
                    let col = if active { MINT } else { ACCENT };
                    fill(ui, tag_rect, 5., tint(col, SIDE, 0.12));
                    center(ui, tag_rect.center(), tag, 11., col);
                }
                if secondary_origin {
                    let is_fetch = b.tracking.is_some();
                    let secondary = hit(
                        ui,
                        rect(x + 43., cy + 2., pc - x - 49., row.bottom() - cy - 2.),
                        ("remote-name", i),
                    ).on_hover_text(if let Some(oid) = &b.tracking {
                        if b.remote.is_some() {
                            tr_format!("{origin}, last fetch\n{oid}\nClick the SHA in the GitHub column to view the server version.", "{origin}, dernier fetch\n{oid}\nLe SHA de la colonne GitHub ouvre la version du serveur.")
                        } else {
                            tr_format!("{origin}, last fetch\n{oid}", "{origin}, dernier fetch\n{oid}")
                        }
                    } else {
                        tr_format!("{origin}   View history", "{origin}   Voir l’historique")
                    });
                    if secondary.clicked() {
                        open_origin = Some(i);
                    }
                    icon(
                        ui,
                        pos2(x + 56., cy + 13.),
                        if is_fetch {
                            ic::CLOUD_ARROW_DOWN
                        } else {
                            ic::CLOUD
                        },
                        13.,
                        BLUE,
                    );
                    let end = if let Some(oid) = &b.tracking {
                        let compact = pc - x < 334.;
                        let width = if compact { 66. } else { 98. };
                        let stamp = rect(pc - width - 13., cy + 4., width, 18.);
                        fill(ui, stamp, 4., tint(BLUE, SIDE, 0.1));
                        let sha = oid.get(..7).unwrap_or(oid);
                        let text = if compact {
                            sha.to_owned()
                        } else {
                            tr_format!("Fetched {sha}", "Fetch {sha}")
                        };
                        center(ui, stamp.center(), &text, 11., BLUE);
                        stamp.left() - 6.
                    } else {
                        pc - 12.
                    };
                    clip(
                        ui,
                        pos2(x + 70., cy + 12.),
                        end - x - 70.,
                        &origin,
                        12.7,
                        if secondary.hovered() { BLUE } else { MUTED },
                        false,
                    );
                } else if b.tracking_only()
                    && let Some(oid) = &b.tracking
                {
                    clip(
                        ui,
                        pos2(x + 49., cy + 12.),
                        pc - x - 61.,
                        &tr_format!(
                            "Last fetch {}",
                            "Dernier fetch {}",
                            oid.get(..7).unwrap_or(oid)
                        ),
                        12.7,
                        MUTED,
                        false,
                    );
                }
                for (p, id, is_local) in [(pc, &b.local, true), (cloud, &b.remote, false)] {
                    if let Some(sha) = id {
                        let a = rect(p - 5., cy - 16., 83., 32.);
                        let res = hit(ui, a, ("sha", i, is_local)).on_hover_text(format!(
                            "{}   {sha}",
                            if is_local {
                                &b.name
                            } else {
                                remote.as_ref().unwrap_or(&b.name)
                            }
                        ));
                        if res.hovered() {
                            fill(ui, a, 6., RAISED);
                        }
                        ui.painter().text(
                            pos2(p, cy),
                            Align2::LEFT_CENTER,
                            sha.get(..7).unwrap_or(sha),
                            FontId::monospace(13.),
                            if res.hovered() { ACCENT } else { MUTED },
                        );
                        if res.clicked() {
                            action = Some((i, is_local));
                        }
                        let opened = action == Some((i, is_local))
                            || (!is_local && open_origin == Some(i) && b.tracking.is_none());
                        if let Some(viewed) =
                            inbox::Viewed::commit(repo, self.copy, is_local, &b.name, sha)
                        {
                            self.inbox.observe(ui, row, viewed, opened);
                        }
                    } else {
                        txt(ui, pos2(p, cy), "—", 15., DIM);
                    }
                }
                let s = self.changes.get(&b.name).unwrap_or(&b.state);
                let (text, c) = if b.tracking_only() {
                    (tr!("Read only", "Lecture seule").into(), MUTED)
                } else if b.tracking.is_some() && (b.local.is_none() || b.local == b.remote) {
                    (tr!("origin differs", "origin diffère").into(), GOLD)
                } else {
                    state(s)
                };
                if c == MINT {
                    icon(ui, pos2(status + 8., cy), ic::CHECK, 16., MINT);
                    txt(ui, pos2(status + 22., cy), &text, 13., MUTED);
                } else {
                    badge(ui, pos2(status, cy), &text, c);
                }
                if (b.local.is_some() && b.remote.is_some() && b.local != b.remote
                    || b.tracking.is_some() && !b.tracking_only())
                    && hit(
                        ui,
                        rect(status - 4., cy - 16., row.right() - status - 60., 32.),
                        ("compare", i),
                    )
                    .on_hover_text(tr!(
                        "Compare versions in the graph",
                        "Comparer les versions dans le graphe"
                    ))
                    .clicked()
                {
                    compare = Some(i);
                }
                if !b.tracking_only() {
                    let dots = rect(row.right() - 56., cy - 16., 36., 32.);
                    if tool(
                        ui,
                        dots,
                        ("manage", i),
                        ic::DOTS_THREE,
                        tr!(
                            "Actions   Push, merge, delete, IDE",
                            "Actions   Push, fusion, suppression, IDE"
                        ),
                        MUTED,
                    ) {
                        manage = Some(i);
                    }
                }
                if i < v.len() - 1 {
                    separator(
                        ui,
                        row.left_bottom() + vec2(14., 0.),
                        row.right_bottom() - vec2(14., 0.),
                    );
                }
            },
        );
        if let Some(i) = compare {
            self.show_graph(repo, Page::Detail, Some(&v[i].name));
        }
        if let Some(i) = manage {
            self.manage(repo, v[i]);
        }
        if let Some(i) = open_origin {
            self.origin_history(repo, v[i]);
        }
        if let Some((i, local)) = action {
            self.history_for(repo, v[i], local);
        }
    }
    pub fn load_checks(&mut self) {
        let Tab::Checks(list) = self.tab else { return };
        if self.prefs.offline {
            self.checks = Some(Err(
                tr!("GitHub sync is paused", "GitHub est en pause").into()
            ));
            return;
        }
        self.checks = None;
        if let Some(r) = self.current() {
            let _ = self
                .work
                .tx
                .send(Request::Checks(r.full().to_owned(), list));
        }
    }
    fn check_rows(&mut self, ui: &mut Ui, r: Rect, kind: CheckList) {
        let mut open = None;
        match &self.checks {
            None => empty(
                ui,
                r,
                ic::CLOCK,
                tr!("Loading from GitHub…", "Lecture de GitHub…"),
                "",
            ),
            Some(Err(e)) => empty(
                ui,
                r,
                ic::WARNING,
                tr!("GitHub unavailable", "GitHub indisponible"),
                e,
            ),
            Some(Ok(data)) => {
                let x = r.left();
                let y = r.top();
                let pr = kind == CheckList::Pulls;
                let total = data.len();
                let (title, none) = match kind {
                    CheckList::Pulls => (
                        tr!("Open pull requests", "Pull requests ouvertes"),
                        tr!("No open pull requests", "Aucune pull request ouverte"),
                    ),
                    CheckList::Actions => (
                        tr!("Recent workflow runs", "Exécutions récentes"),
                        tr!("No recent workflow runs", "Aucune exécution récente"),
                    ),
                };
                bold(
                    ui,
                    pos2(x, y + 14.),
                    &format!("{title}   {total}"),
                    16.,
                    TEXT,
                );
                let list = Rect::from_min_max(pos2(x, y + 46.), r.max);
                rule(ui, list.left_top(), list.right_top());
                if data.is_empty() {
                    empty(
                        ui,
                        list,
                        if pr { ic::GIT_PULL_REQUEST } else { ic::PULSE },
                        none,
                        "",
                    );
                    return;
                }
                rows(
                    ui,
                    list.shrink(6.),
                    ("checks", &self.selection, kind),
                    64.,
                    total,
                    |ui, i, row| {
                        let item = &data[i];
                        let click = hit(ui, row, ("link", i));
                        surface(ui, &click, row, false, BG);
                        let opened = click.clicked() && item.url.starts_with("https://github.com/");
                        if pr || item.state == CheckState::Failed {
                            self.inbox.observe(
                                ui,
                                row,
                                inbox::Viewed::Check(&self.selection, item.id),
                                opened,
                            );
                        }
                        if opened {
                            open = Some(item.url.clone());
                        }
                        let cy = row.center().y;
                        let (glyph, c) = check_style(item.state);
                        icon(ui, pos2(x + 30., cy), glyph, 21., c);
                        clip(
                            ui,
                            pos2(x + 55., cy - 10.),
                            r.width() - 115.,
                            &item.title,
                            15.,
                            TEXT,
                            true,
                        );
                        clip(
                            ui,
                            pos2(x + 55., cy + 12.),
                            r.width() - 115.,
                            &item.info,
                            13.,
                            if pr { MUTED } else { c },
                            false,
                        );
                        icon(
                            ui,
                            row.right_center() - vec2(21., 0.),
                            ic::ARROW_SQUARE_OUT,
                            17.,
                            DIM,
                        );
                    },
                );
            }
        }
        if let Some(url) = open {
            self.open(url);
        }
    }

    pub fn creation(&mut self, ctx: &Context) {
        let Some((mut name, mut from, mut id)) = self.new_branch.take() else {
            return;
        };
        let repo = self.current().cloned();
        let Some(local) = repo.as_ref().and_then(|r| r.copies.get(self.copy)) else {
            return;
        };
        let modal = actions::dialog("new_branch").show(ctx, |ui| {
            ui.set_width(410.);
            ui.spacing_mut().item_spacing = vec2(8., 13.);
            ui.heading(tr!("Create a local branch", "Créer une branche locale"));
            ui.label(tr!(
                "The current branch and files will stay unchanged.",
                "La branche active et les fichiers resteront inchangés."
            ));
            ui.label(tr!("From branch", "Depuis la branche"));
            ComboBox::from_id_salt("base")
                .selected_text(&from)
                .width(399.)
                .show_ui(ui, |ui| {
                    for (n, oid) in &local.heads {
                        if ui.selectable_label(n == &from, n).clicked() {
                            from = n.clone();
                            id = oid.clone();
                        }
                    }
                });
            ui.add(
                TextEdit::singleline(&mut name)
                    .desired_width(396.)
                    .hint_text(tr!("New branch name", "Nom de la nouvelle branche")),
            );
            let stale = local.heads.get(&from) != Some(&id);
            let valid = gitluneo::ops::valid_branch(&name).is_ok()
                && !local.heads.contains_key(&name)
                && !stale;
            if stale {
                ui.colored_label(
                    GOLD,
                    tr!(
                        "The source changed. Select it again.",
                        "La source a changé. Sélectionne-la à nouveau."
                    ),
                );
            } else if !valid && !name.is_empty() {
                ui.colored_label(
                    GOLD,
                    tr!(
                        "Invalid name or name already taken.",
                        "Nom invalide ou déjà utilisé."
                    ),
                );
            }
            ui.horizontal(|ui| {
                if ui.button(tr!("Cancel", "Annuler")).clicked() {
                    return true;
                }
                if ui
                    .add_enabled(
                        valid,
                        Button::new(tr!("Create locally", "Créer sur ce PC")).fill(PRIMARY_DARK),
                    )
                    .clicked()
                {
                    if self
                        .work
                        .disk
                        .send(Task::Create(local.path.clone(), name.clone(), id.clone()))
                        .is_ok()
                    {
                        self.running =
                            Some(tr!("Creating branch", "Création de la branche").into());
                    }
                    return true;
                }
                false
            })
            .inner
        });
        if !modal.inner && !modal.should_close() {
            self.new_branch = Some((name, from, id));
        }
    }
}

fn check_style(state: CheckState) -> (&'static str, C) {
    match state {
        CheckState::Pull => (ic::GIT_PULL_REQUEST, ACCENT),
        CheckState::Success => (ic::CHECK_CIRCLE, MINT),
        CheckState::Cancelled => (ic::PROHIBIT, MUTED),
        CheckState::Running => (ic::PULSE, GOLD),
        CheckState::Failed => (ic::X_CIRCLE, RED),
        CheckState::Other => (ic::CLOCK, BLUE),
    }
}

#[test]
fn action_status_colors_follow_github() {
    for (status, color) in [
        ("success", MINT),
        ("cancelled", MUTED),
        ("in_progress", GOLD),
        ("failure", RED),
        ("timed_out", RED),
        ("action_required", RED),
        ("queued", BLUE),
    ] {
        assert_eq!(check_style(CheckState::workflow(status)).1, color);
    }
}
