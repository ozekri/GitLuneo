#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[macro_use]
extern crate gitluneo;
use gitluneo::i18n::Language;
mod account;
mod actions;
mod dashboard;
mod detail;
mod extra;
mod graph;
mod inbox;
mod landscape;
mod moon;
mod paint;
#[cfg(feature = "qa")]
mod qa;
mod timeline;
mod update;
use gitluneo::worker::Event;
use gitluneo::{cache::Store, model::*, worker::*};
use paint::*;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(PartialEq, Eq, Clone, Copy, Debug, Hash)]
enum Page {
    Home,
    GraphIndex,
    Graph,
    Activity,
    Settings,
    Notifications,
    Detail,
}
#[derive(PartialEq, Eq, Clone, Copy, Debug, Hash)]
enum Filter {
    All,
    Cloud,
    Local,
    Attention,
    Stars,
    Pulls,
}
#[derive(PartialEq, Eq, Clone, Copy, Debug, Hash)]
enum Tab {
    Branches,
    History,
    Checks,
}

struct App {
    write_enabled: bool,
    prefs: Settings,
    snap: Snapshot,
    db: Option<Store>,
    accounts: Option<account::Picker>,
    repos: Vec<Arc<Repo>>,
    current_branches: Arc<Vec<Branch>>,
    work: Workers,
    updates: update::Updater,
    inbox: inbox::Inbox,
    logo: TextureHandle,
    landscape: TextureHandle,
    page: Page,
    back: Page,
    filter: Filter,
    sort_alpha: bool,
    query: String,
    selection: String,
    copy: usize,
    tab: Tab,
    branch_query: String,
    changes: HashMap<String, State>,
    delta_id: String,
    explorer: timeline::Explorer,
    dialog: Option<actions::Dialog>,
    running: Option<String>,
    confirm_exit: bool,
    failed_job: Option<String>,
    tracked: Option<gitluneo::history::Tip>,
    checks: Option<Result<Checks, String>>,
    new_branch: Option<(String, String, String)>,
    busy: bool,
    feed: extra::Scope,
    scanning: bool,
    next_focus: Instant,
    focusing: bool,
    due: Instant,
    rescan: Instant,
    warning: String,
    scan_counts: (usize, usize),
    toast: Option<(Instant, String)>,
    graph_origin: Page,
    saved_graph: Option<timeline::Bookmark>,
    #[cfg(feature = "qa")]
    qa: qa::Probe,
}
// No old OAuth credential or Git login should trigger requests on upgrade.
// Keep the snapshot and favorites for a reconnect to the same account.
fn prepare_session(prefs: &mut Settings, snap: &Snapshot) -> bool {
    prefs.account.clone_from(&snap.login);
    if prefs.account.is_empty() {
        prefs.offline = true;
        return false;
    }
    prefs.onboarded = true;
    if !prefs.gcm {
        prefs.offline = true;
        return true;
    }
    false
}

impl App {
    fn new(ctx: &Context) -> Self {
        setup(ctx);
        #[cfg(not(test))]
        let mut warn = String::new();
        #[cfg(not(test))]
        let db = Store::open().and_then(|db| Ok((db.load()?, db)));
        #[cfg(not(test))]
        let ((mut prefs, snap), db) = match db {
            Ok((data, db)) => (data, Some(db)),
            Err(e) => {
                warn = tr_format!("Cache unavailable: {e}", "Cache indisponible : {e}");
                (Default::default(), None)
            }
        };
        #[cfg(test)]
        let (mut prefs, snap, db, warn) = (
            Settings {
                offline: true,
                language: Some(Language::English),
                onboarded: true,
                ..Default::default()
            },
            Snapshot::default(),
            None,
            String::new(),
        );
        let language = Language::for_profile(
            prefs.language,
            prefs.onboarded || !snap.login.is_empty() || !prefs.roots.is_empty(),
        );
        prefs.language = Some(language);
        language.activate();
        let mut args = std::env::args_os().skip(1);
        while let Some(key) = args.next() {
            if key == "--root"
                && let Some(path) = args
                    .next()
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute() && p.is_dir() && !prefs.roots.contains(p))
            {
                prefs.roots.push(path);
            }
        }
        let migrate = prepare_session(&mut prefs, &snap);
        let work = Workers::start(ctx);
        let accounts = if migrate {
            Some(account::Picker::migration(&work))
        } else {
            (!prefs.onboarded).then(|| account::Picker::load(&work))
        };
        let mut inbox = inbox::Inbox::default();
        inbox.seed(&prefs, &snap);
        let logo = Self::load_logo(ctx);
        Self {
            accounts,
            write_enabled: false,
            repos: merge(&snap).into_iter().map(Arc::new).collect(),
            current_branches: Default::default(),
            prefs,
            snap,
            db,
            work,
            logo,
            landscape: landscape::create(ctx),
            page: Page::Home,
            back: Page::Home,
            filter: Filter::All,
            sort_alpha: false,
            query: String::new(),
            selection: String::new(),
            copy: 0,
            tab: Tab::Branches,
            branch_query: String::new(),
            changes: HashMap::new(),
            delta_id: String::new(),
            explorer: Default::default(),
            dialog: None,
            running: None,
            updates: Default::default(),
            inbox,
            confirm_exit: false,
            failed_job: None,
            tracked: None,
            checks: None,
            new_branch: None,
            busy: false,
            feed: extra::Scope::All,
            scanning: false,
            next_focus: Instant::now(),
            focusing: false,
            due: Instant::now() + Duration::from_secs(30),
            rescan: Instant::now() + Duration::from_secs(30),
            warning: warn,
            scan_counts: (0, 0),
            toast: None,
            graph_origin: Page::GraphIndex,
            saved_graph: None,
            #[cfg(feature = "qa")]
            qa: qa::Probe::new(),
        }
    }
    fn after_first_frame(&mut self, ctx: &Context) {
        if let Some(message) = update::first_frame() {
            self.note(message.into());
        }
        self.updates.start(ctx);
        self.scan();
        if self.snap.synced == 0 {
            self.sync();
        } else if !self.prefs.offline {
            self.due = Instant::now() + Duration::from_millis(400);
            ctx.request_repaint_after(Duration::from_millis(410));
        }
    }
    fn save(&mut self) {
        if let Some(db) = &self.db
            && let Err(e) = db.save(&self.prefs, &self.snap)
        {
            self.note(tr_format!(
                "Could not save the cache: {e}",
                "Écriture du cache impossible : {e}"
            ));
        }
    }
    fn note(&mut self, msg: String) {
        self.toast = Some((Instant::now(), msg));
    }
    fn scan(&mut self) {
        self.scanning = true;
        self.rescan = Instant::now() + Duration::from_secs(600);
        let _ = self.work.disk.send(Task::Scan(self.prefs.roots.clone()));
    }
    fn refresh_local(&mut self) {
        self.rescan =
            Instant::now() + Duration::from_secs(if self.inbox.sleeping { 900 } else { 300 });
        if !self.scanning {
            let _ = self.work.disk.send(Task::Refresh(
                self.snap.locals.iter().map(|l| l.path.clone()).collect(),
            ));
        }
    }
    fn sync(&mut self) {
        if self.busy
            || self.prefs.offline
            || self.accounts.is_some()
            || self.prefs.account.is_empty()
        {
            return;
        }
        self.busy = self
            .work
            .tx
            .send(Request::Sync(self.prefs.account.clone()))
            .is_ok();
    }
    fn rebuild(&mut self) {
        self.repos = merge(&self.snap).into_iter().map(Arc::new).collect();
        if matches!(self.page, Page::Detail | Page::Graph) {
            if let Some(r) = self.repos.iter().find(|r| r.key == self.selection) {
                self.copy = self.copy.min(r.copies.len().saturating_sub(1));
                if !self.inbox.sleeping {
                    self.compare();
                }
            } else {
                self.page = Page::Home;
            }
        }
        self.save();
    }
    fn local_refresh(&mut self, mut local: Local, refs_only: bool) -> bool {
        let Some(old) = self.snap.locals.iter_mut().find(|l| l.path == local.path) else {
            return false;
        };
        if refs_only {
            local.modified = old.modified;
        }
        if *old == local {
            return false;
        }
        self.inbox
            .local_change(&self.prefs, &self.snap.remotes, old, &local);
        let renamed = old.origin != local.origin;
        *old = local;
        if renamed {
            self.inbox.restrict(&self.prefs, &self.snap);
        }
        true
    }
    fn tick(&mut self, ctx: &Context) {
        let now = Instant::now();
        if !self.busy && self.accounts.is_none() && !self.prefs.offline && now >= self.due {
            self.sync();
        }
        if !self.scanning && now >= self.rescan && !self.prefs.roots.is_empty() {
            self.refresh_local();
        }
        if !self.busy
            && self.accounts.is_none()
            && !self.focusing
            && !self.inbox.sleeping
            && !self.prefs.offline
            && self.warning.is_empty()
            && matches!(self.page, Page::Detail | Page::Graph)
            && ctx.input(|i| i.focused)
            && now >= self.next_focus
            && self.due > now + Duration::from_secs(8)
            && let Some(remote) = self.current().and_then(|r| r.remote.as_ref())
        {
            self.focusing = self
                .work
                .tx
                .send(Request::Focus(remote.full.clone()))
                .is_ok();
            self.next_focus = now + Duration::from_secs(30);
        }
        let mut changed = false;
        while let Ok(event) = self.work.rx.try_recv() {
            match event {
                Event::AccessChanged(result) => {
                    self.busy = false;
                    self.write_enabled = false;
                    if let Ok(enabled) = result {
                        self.write_enabled = enabled;
                        self.note(if enabled {
                            tr!("Remote writes enabled in GitLuneo.", "Écriture distante activée dans GitLuneo.")
                        } else {
                            tr!("GitLuneo is now read only. GitHub permissions are unchanged.", "GitLuneo est en lecture seule. Les droits GitHub restent inchangés.")
                        }.into());
                    } else {
                        // Keep the user's snapshot and favorites if the Windows vault fails.
                        self.prefs.offline = true;
                        self.prefs.gcm = false;
                        self.stop_history();
                        let _ = self.work.tx.send(Request::Reset);
                        self.save();
                        self.warning = tr!(
                            "Could not save your access preference. Sign in again.",
                            "Enregistrement impossible. Reconnecte-toi."
                        )
                        .into();
                    }
                }
                Event::Accounts(result, available) => {
                    if let Some(picker) = &mut self.accounts {
                        picker.listed(result, available);
                    }
                }
                Event::Sync(result) => {
                    self.busy = false;
                    self.next_focus = now + Duration::from_secs(30);
                    self.due = now + Duration::from_secs(if result.is_ok() { 120 } else { 300 });
                    let chosen = self.accounts.as_mut().and_then(|picker| {
                        picker.flow = None;
                        picker.connecting.take()
                    });
                    if self.prefs.offline && chosen.is_none() {
                        continue;
                    }
                    match result {
                        Ok((login, remotes, write)) => {
                            let expected = chosen.as_ref().unwrap_or(&self.prefs.account);
                            if !expected.is_empty() && !login.eq_ignore_ascii_case(expected) {
                                self.account_error(
                                    tr!(
                                        "Unexpected GitHub account. Sign in again.",
                                        "Compte GitHub inattendu. Reconnecte-toi."
                                    )
                                    .into(),
                                );
                                continue;
                            }
                            if chosen.is_some() {
                                if !self.snap.login.eq_ignore_ascii_case(&login) {
                                    self.clear_remote();
                                }
                                self.accounts = None;
                                self.prefs.onboarded = true;
                                self.prefs.offline = false;
                                self.page = Page::Home;
                            }
                            self.write_enabled = write;
                            self.prefs.gcm = true;
                            if chosen.is_some() {
                                self.stop_history();
                                self.saved_graph = None;
                                self.checks = None;
                                self.explorer = Default::default();
                            }
                            self.prefs.account = login.clone();
                            self.inbox.replace_remote(
                                &self.prefs,
                                &mut self.snap,
                                login,
                                remotes,
                                chosen.is_some(),
                            );
                            self.warning.clear();
                            changed = true;
                            if !self.inbox.sleeping
                                && self.page == Page::Detail
                                && self.tab == Tab::Checks
                            {
                                self.load_checks();
                            }
                        }
                        Err(e) => {
                            self.write_enabled = false;
                            self.account_error(e)
                        }
                    }
                }
                Event::Focus(full, result) => {
                    self.focusing = false;
                    if self.prefs.offline || self.busy {
                        continue;
                    }
                    match result {
                        Ok(next) if next.full == full => {
                            if let Some(i) = self
                                .snap
                                .remotes
                                .iter()
                                .position(|old| old.full == full && old != &next)
                            {
                                let mut updated = self.snap.remotes.clone();
                                updated[i] = next;
                                let last_full = self.snap.synced;
                                let login = self.snap.login.clone();
                                self.inbox.replace_remote(
                                    &self.prefs,
                                    &mut self.snap,
                                    login,
                                    updated,
                                    false,
                                );
                                self.snap.synced = last_full;
                                changed = true;
                            }
                        }
                        Ok(_) => self.sync(),
                        Err(msg) => self.note(tr_format!(
                            "Could not refresh repository: {msg}",
                            "Actualisation du dépôt indisponible : {msg}"
                        )),
                    }
                }
                Event::Scan(roots, locals, skipped, missing) => {
                    if self.prefs.roots != roots {
                        continue;
                    }
                    self.scanning = false;
                    self.scan_counts = (skipped, missing);
                    for item in &locals {
                        if let Some(old) = self.snap.locals.iter().find(|l| l.path == item.path) {
                            self.inbox
                                .local_change(&self.prefs, &self.snap.remotes, old, item);
                        } else {
                            self.inbox.discovered(&self.prefs, item);
                        }
                    }
                    self.snap.locals = locals;
                    self.inbox.restrict(&self.prefs, &self.snap);
                    changed = true;
                }
                Event::Refs(local) => changed |= self.local_refresh(local, true),
                Event::Update(local) => changed |= self.local_refresh(local, false),
                Event::Failures(ticket, repo, page) => {
                    self.inbox
                        .failures(&self.prefs, &self.snap, ticket, repo, page);
                }
                Event::Previews(data) => self.inbox.previews(data),
                Event::Folder(path) => {
                    if !self.prefs.roots.contains(&path) {
                        self.prefs.roots.push(path);
                        self.save();
                        self.scan();
                        self.note(
                            tr!(
                                "Looking for repositories…",
                                "Recherche des dépôts en cours…"
                            )
                            .into(),
                        );
                    }
                }
                Event::Created(Ok(name)) => {
                    self.new_branch = None;
                    self.running = None;
                    self.confirm_exit = false;
                    self.note(tr_format!(
                        "Created local branch “{name}”.",
                        "Branche locale « {name} » créée."
                    ));
                }
                Event::Delta(key, data) => {
                    if key == self.delta_id {
                        self.changes = data;
                    }
                }
                Event::HistoryPart(id, data) => {
                    if self.explorer.ticket == id {
                        self.explorer.data.receive(data, self.explorer.depth);
                    }
                }
                Event::HistoryDone(id, err) => {
                    if self.explorer.ticket == id {
                        self.explorer.loading = false;
                        self.explorer.problem = err;
                        if std::mem::take(&mut self.explorer.pending)
                            && self.explorer.problem.is_none()
                            && let Some(repo) = self.current().cloned()
                        {
                            self.fetch_history(&repo, false);
                        }
                    }
                }
                Event::Operation(outcome) => {
                    self.running = None;
                    self.confirm_exit = false;
                    if let Some(path) = outcome.local {
                        let _ = self.work.disk.send(Task::Refresh(vec![path]));
                    }
                    if let Some(full) = outcome.remote
                        && !self.prefs.offline
                    {
                        // The network worker serialises this behind any in-flight index.
                        self.focusing = self.work.tx.send(Request::Focus(full)).is_ok();
                        self.next_focus = now + Duration::from_secs(30);
                    }
                    match outcome.result {
                        Ok(message) => self.note(message),
                        Err(msg) => self.failed_job = Some(msg),
                    }
                }
                Event::Checks(repo, result) => {
                    if self.current().is_some_and(|r| r.full() == repo) {
                        self.checks = Some(result);
                    }
                }
                Event::Created(Err(e)) => {
                    self.running = None;
                    self.confirm_exit = false;
                    self.failed_job = Some(e);
                }
                Event::Error(e) => self.note(e),
            }
        }
        if changed {
            self.rebuild();
        }
        // Wake on real deadlines, even after input resets the idle timer.
        let mut wake = Duration::from_secs(if self.inbox.sleeping { 900 } else { 30 });
        if !self.scanning && !self.prefs.roots.is_empty() {
            wake = wake.min(self.rescan.saturating_duration_since(now));
        }
        if !self.busy
            && !self.focusing
            && self.accounts.is_none()
            && self.warning.is_empty()
            && let Some(next) = self
                .inbox
                .workflows(&self.prefs, &self.snap, &self.work, now)
        {
            wake = wake.min(next.saturating_duration_since(now));
        }
        if !self.busy && self.accounts.is_none() && !self.prefs.offline {
            wake = wake.min(self.due.saturating_duration_since(now));
            if !self.inbox.sleeping
                && matches!(self.page, Page::Detail | Page::Graph)
                && self.next_focus > now
            {
                wake = wake.min(self.next_focus - now);
            }
        }
        ctx.request_repaint_after(wake);
        if self
            .toast
            .as_ref()
            .is_some_and(|(t, _)| t.elapsed() > Duration::from_secs(5))
        {
            self.toast = None;
        }
        if let Some((t, _)) = &self.toast {
            ctx.request_repaint_after(Duration::from_secs(5).saturating_sub(t.elapsed()));
        }
    }
    fn current(&self) -> Option<&Arc<Repo>> {
        self.repos.iter().find(|r| r.key == self.selection)
    }
    fn select(&mut self, key: String) {
        if self.page != Page::Detail {
            self.back = if self.page == Page::Graph {
                Page::GraphIndex
            } else {
                self.page
            };
        }
        self.work.loader.cancel();
        self.selection = key;
        self.saved_graph = None;
        self.next_focus = Instant::now() + Duration::from_secs(30);
        self.page = Page::Detail;
        self.tab = Tab::Branches;
        self.copy = 0;
        self.branch_query.clear();
        self.checks = None;
        self.explorer = Default::default();
        self.tracked = None;
        self.compare();
    }
    fn compare(&mut self) {
        self.changes.clear();
        self.delta_id.clear();
        let Some(repo) = self.current().cloned() else {
            return;
        };
        self.current_branches = Arc::new(repo.branches(self.copy));
        if self.explorer.depth > 0 {
            self.explorer.stale = self.history_tips() != self.explorer.data.tips;
        }
        if let Some(local) = repo.copies.get(self.copy) {
            let pairs: Vec<_> = self
                .current_branches
                .iter()
                .filter(|b| b.state == State::Different)
                .filter_map(|b| Some((b.name.clone(), b.local.clone()?, b.remote.clone()?)))
                .collect();
            let key = format!("{}:{:?}", local.path.display(), pairs);
            if !pairs.is_empty() {
                let _ = self
                    .work
                    .disk
                    .send(Task::Compare(key.clone(), local.path.clone(), pairs));
            }
            self.delta_id = key;
        }
    }
    fn open(&self, target: String) {
        let port = self.work.port.clone();
        std::thread::spawn(move || {
            if open::that(target).is_err() {
                port.send(Event::Error(
                    tr!("Could not open", "Ouverture impossible").into(),
                ));
            }
        });
    }
    fn favorite(&mut self, key: String) {
        if !self.prefs.stars.remove(&key) {
            self.prefs.stars.insert(key);
        }
        self.alerts_changed();
    }
    fn visible(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        let mut v: Vec<_> = self
            .repos
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                (match self.filter {
                    Filter::All => true,
                    Filter::Pulls => r.remote.as_ref().is_some_and(|g| g.prs > 0),
                    Filter::Local => r.on_pc(),
                    Filter::Cloud => r.remote.is_some(),
                    Filter::Attention => r.attention,
                    Filter::Stars => self.prefs.stars.contains(&r.key),
                }) && q.split_whitespace().all(|word| r.search.contains(word))
            })
            .map(|(i, _)| i)
            .collect();
        if self.sort_alpha {
            v.sort_by_cached_key(|&i| self.repos[i].name.to_lowercase());
        }
        v
    }
}

impl App {
    fn set_language(&mut self, ctx: &Context, choice: Language) {
        self.prefs.language = Some(choice);
        self.toast = None;
        self.save();
        ctx.request_repaint();
    }

    fn load_logo(ctx: &Context) -> TextureHandle {
        ctx.load_texture(
            "moon",
            ColorImage::from_rgba_unmultiplied([128, 128], &moon::pixels(128)),
            TextureOptions::LINEAR,
        )
    }

    fn has_modal(&self) -> bool {
        self.updates.modal()
            || self.confirm_exit
            || self.dialog.is_some()
            || self.failed_job.is_some()
            || self.explorer.inspector.is_some()
            || self.explorer.branch_menu
    }

    fn render(&mut self, ctx: &Context) {
        // Use the same language for an entire frame, including overlays.
        if let Some(language) = self.prefs.language
            && Language::current() != language
        {
            language.activate();
        }
        self.tick(ctx);
        self.update_tick(ctx);
        if self.updates.closing() {
            return;
        }
        if self.accounts.is_some() {
            self.account_screen(ctx);
            #[cfg(feature = "qa")]
            self.probe(ctx);
            return;
        }
        let modal = self.has_modal();
        if !modal
            && self.new_branch.is_none()
            && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::B))
        {
            self.toggle_sidebar();
        }
        if !modal && ctx.input(|i| i.key_pressed(Key::F5)) {
            self.sync();
            self.refresh_local();
        }
        if !modal && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.new_branch.is_some() {
                self.new_branch = None;
            } else if self.page == Page::Detail {
                if self.tab != Tab::History || !self.explorer.escape_find(ctx) {
                    self.back_from_detail();
                }
            } else if self.page == Page::Notifications {
                self.page = Page::Settings;
            } else if self.page == Page::Graph {
                if !self.explorer.escape_find(ctx) {
                    self.leave_graph();
                }
            } else if !self.query.is_empty() {
                self.query.clear();
            } else {
                self.page = Page::Home;
                self.filter = Filter::All;
            }
        }
        if !modal
            && self.new_branch.is_none()
            && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K))
        {
            self.page = if matches!(self.page, Page::Graph | Page::GraphIndex) {
                Page::GraphIndex
            } else {
                Page::Home
            };
            ctx.memory_mut(|m| m.request_focus(Id::new("search")));
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(p) = f.path.filter(|p| p.is_dir()) {
                self.work.port.send(Event::Folder(p));
            }
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let bounds = ui.max_rect();
                let side = if self.prefs.compact {
                    70.
                } else if bounds.width() < 1100. {
                    200.
                } else {
                    232.
                };
                self.sidebar(
                    ui,
                    Rect::from_min_max(bounds.min, pos2(side, bounds.bottom())),
                );
                let mut r = Rect::from_min_max(pos2(side, bounds.top()), bounds.max);
                let top = rect(r.left(), r.top(), r.width(), 70.);
                if self.page == Page::Graph {
                    self.graph_header(ui, top);
                } else {
                    self.top(ui, top);
                }
                r.min.y += 70.;
                if self.page == Page::Graph {
                    let gap = if r.width() > 900. { 20. } else { 12. };
                    r = r.shrink(gap);
                } else {
                    let gap = if r.width() > 900. { 32. } else { 22. };
                    r = r.shrink2(vec2(gap, 22.));
                }
                if !self.warning.is_empty() && !self.prefs.offline && self.page != Page::Settings {
                    let warn = rect(r.left(), r.top(), r.width(), 34.);
                    fill(ui, warn, 7., tint(GOLD, BG, 0.12));
                    icon(
                        ui,
                        warn.left_center() + vec2(17., 0.),
                        ic::WARNING_CIRCLE,
                        18.,
                        GOLD,
                    );
                    clip(
                        ui,
                        warn.left_center() + vec2(35., 0.),
                        r.width() - 60.,
                        &self.warning,
                        13.,
                        GOLD,
                        true,
                    );
                    if hit(ui, warn, "warn").on_hover_text(&self.warning).clicked() {
                        self.page = Page::Settings;
                    }
                    r.min.y += 48.;
                }
                match self.page {
                    Page::Home => self.home(ui, r),
                    Page::Detail => self.detail(ui, r),
                    Page::Settings => self.settings(ui, r),
                    Page::Notifications => self.notification_settings(ui, r),
                    Page::GraphIndex => self.graph_index(ui, r),
                    Page::Graph => self.graph_view(ui, r),
                    Page::Activity => self.activity(ui, r),
                }
                if let Some(job) = &self.running {
                    let b = rect(bounds.right() - 372., bounds.bottom() - 64., 352., 46.);
                    panel(ui, b, 11., RAISED);
                    ui.put(
                        rect(b.left() + 10., b.top() + 10., 26., 26.),
                        Spinner::new().size(19.).color(ACCENT),
                    );
                    clip(
                        ui,
                        b.left_center() + vec2(48., 0.),
                        288.,
                        &format!("{job}…"),
                        14.,
                        TEXT,
                        true,
                    );
                } else if let Some((_, msg)) = &self.toast {
                    let b = rect(bounds.right() - 466., bounds.bottom() - 64., 446., 46.);
                    panel(ui, b, 10., RAISED);
                    clip(
                        ui,
                        b.left_center() + vec2(16., 0.),
                        410.,
                        msg,
                        14.,
                        TEXT,
                        true,
                    );
                }
            });
        if self.page != Page::Graph
            && (self.page != Page::Detail || self.tab != Tab::History)
            && self.explorer.loading
        {
            self.stop_history();
        }
        self.creation(ctx);
        self.actions(ctx);
        self.inspect_commit(ctx);
        self.update_dialog(ctx);
        #[cfg(feature = "qa")]
        self.probe(ctx);
    }
}
#[cfg(test)]
mod interaction;
mod native;
fn main() {
    if !update::dispatch() {
        native::run();
    }
}
