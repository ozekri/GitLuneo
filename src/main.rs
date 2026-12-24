#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[macro_use]
extern crate gitluneo;
use gitluneo::i18n::Language;
mod account;
mod actions;
mod activity;
mod dashboard;
mod detail;
mod graph;
mod inbox;
mod landscape;
mod moon;
mod paint;
#[cfg(feature = "qa")]
mod qa;
mod refresh;
mod settings;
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
    Checks(CheckList),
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
    checks: Option<Result<Vec<gitluneo::model::Link>, String>>,
    new_branch: Option<(String, String, String)>,
    refresh: refresh::Refresh,
    feed: activity::Scope,
    warning: String,
    toast: Option<(Instant, String)>,
    graph_origin: Page,
    saved_graph: Option<timeline::Bookmark>,
    #[cfg(feature = "qa")]
    qa: qa::Probe,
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
        let migrate = account::prepare_session(&mut prefs, &snap);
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
            refresh: refresh::Refresh::new(Instant::now()),
            feed: activity::Scope::All,
            warning: warn,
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
            self.refresh.resume(ctx);
        }
    }
    fn save_settings(&mut self) {
        if let Some(db) = &self.db {
            self.report_save(db.save_settings(&self.prefs));
        }
    }

    fn save_workspace(&mut self) {
        if let Some(db) = &self.db {
            self.report_save(db.save(&self.prefs, &self.snap));
        }
    }

    fn report_save(&mut self, result: anyhow::Result<()>) {
        if let Err(e) = result {
            self.note(tr_format!(
                "Could not save the cache: {e}",
                "Écriture du cache impossible : {e}"
            ));
        }
    }
    fn note(&mut self, msg: String) {
        self.toast = Some((Instant::now(), msg));
    }
    fn current(&self) -> Option<&Arc<Repo>> {
        self.repos.iter().find(|r| r.key == self.selection)
    }
    fn select(&mut self, key: String) {
        self.select_copy(key, 0);
    }
    fn select_copy(&mut self, key: String, copy: usize) {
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
        self.refresh.defer_focus(Instant::now());
        self.page = Page::Detail;
        self.tab = Tab::Branches;
        self.copy = copy;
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
        self.save_settings();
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
        let modal = self.has_modal();
        self.inbox.begin_reading(
            ctx.input(|i| i.focused)
                && self.accounts.is_none()
                && self.new_branch.is_none()
                && !modal,
        );
        if self.accounts.is_some() {
            self.account_screen(ctx);
            #[cfg(feature = "qa")]
            self.probe(ctx);
            return;
        }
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
        self.inbox.finish_reading(ctx);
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
