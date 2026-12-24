use super::*;
pub fn mark(label: &str) {
    if let Some(path) = std::env::var_os("GITLUNEO_PROFILE") {
        use std::{io::Write, sync::OnceLock};
        static START: OnceLock<Instant> = OnceLock::new();
        let ms = START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
        {
            let _ = writeln!(f, "{label} {ms:.1}");
        }
    }
}
pub fn screenshot(path: PathBuf, image: &ColorImage) {
    let mut data = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
    for px in &image.pixels {
        data.extend_from_slice(&px.to_array()[..3]);
    }
    std::fs::write(path, data).unwrap();
}

pub struct Probe {
    start: Instant,
    phase: usize,
    sent: bool,
    settle: u8,
}
impl Probe {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            phase: 0,
            sent: false,
            settle: 2,
        }
    }
}
impl App {
    pub fn probe(&mut self, ctx: &Context) {
        if std::env::var_os("GITLUNEO_PROFILE").is_some() {
            if self.qa.phase < 120 {
                ctx.request_repaint();
            } else if self.qa.phase == 120 {
                mark("frames");
            }
            self.qa.phase += 1;
            return;
        }
        let Some(dir) = std::env::var_os("GITLUNEO_QA").map(PathBuf::from) else {
            return;
        };
        let t = self.qa.start.elapsed();
        if self.qa.phase == 0 {
            let _ = std::fs::write(
                dir.join("startup.txt"),
                format!("first ui {:?} / {} repos", t, self.repos.len()),
            );
            self.qa.phase = 1;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        let history_busy = self.explorer.loading || self.explorer.loading_lines();
        let waiting = (self.page == Page::Graph && history_busy)
            || (self.page == Page::Detail
                && ((self.tab == Tab::History && history_busy)
                    || (matches!(self.tab, Tab::Checks(_)) && self.checks.is_none())))
            || self.refresh.busy
            || self.refresh.scanning;
        if waiting && t.as_secs() < 45 {
            return;
        }
        if t.as_millis() < 650 {
            return;
        }
        if self.qa.settle > 0 {
            self.qa.settle -= 1;
            return;
        }
        if !self.qa.sent {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
            self.qa.sent = true;
        }
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            screenshot(dir.join(format!("frame{}.ppm", self.qa.phase)), &image);
            self.qa.phase += 1;
            self.qa.settle = 7;
            self.qa.sent = false;
            if self.accounts.is_some() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            match self.qa.phase {
                2 => self.page = Page::GraphIndex,
                3 => {
                    if let Some(r) = self.repos.iter().find(|r| r.branch_count > 2 && r.on_pc()) {
                        self.select(r.key.clone());
                    }
                }
                4 => self.page = Page::Settings,
                5 => self.page = Page::Activity,
                6 => {
                    if let Some(repo) = self.current().cloned() {
                        self.show_graph(&repo, Page::GraphIndex, None);
                    }
                }
                7 | 8 => {
                    self.page = Page::Detail;
                    if let Some(repo) = self.current().cloned()
                        && let Some(b) = repo
                            .branches(0)
                            .iter()
                            .find(|b| b.local.is_some() && b.remote.is_some())
                    {
                        self.history_for(&repo, b, self.qa.phase == 7);
                    }
                }
                9 => {
                    self.tab = Tab::Checks(CheckList::Pulls);
                    self.load_checks();
                }
                10 => {
                    self.page = Page::Home;
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(940., 640.)));
                }
                11 => self.page = Page::Settings,
                12 => {
                    self.page = Page::Detail;
                    self.tab = Tab::Branches;
                }
                13 => {
                    self.page = Page::GraphIndex;
                }
                14 => {
                    self.page = Page::Detail;
                    if let Some(r) = self.current().cloned() {
                        self.show_graph(&r, Page::Detail, None);
                    }
                }
                15 => {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1250., 810.)));
                }
                16 => {
                    if let Some(r) = self.current().cloned()
                        && let Some(b) = r
                            .branches(0)
                            .iter()
                            .find(|b| b.local.is_some() && b.name != "main")
                    {
                        self.manage(&r, b);
                    }
                }
                17 => {
                    self.dialog = None;
                    if let Some(r) = self.current().cloned() {
                        self.ide(&r, None);
                    }
                }
                18 => {
                    self.dialog = None;
                    self.explorer.inspector = self.explorer.data.rows.first().map(|r| r.id.clone());
                }
                19 => {
                    self.explorer.inspector = None;
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(940., 640.)));
                    if let Some(r) = self.current().cloned()
                        && let Some(b) = r
                            .branches(0)
                            .iter()
                            .find(|b| b.local.is_some() && b.remote.is_some() && b.name != "main")
                    {
                        self.manage(&r, b);
                    }
                }
                20 => {
                    self.dialog = None;
                    self.prefs.compact = true;
                    self.page = Page::Home;
                }
                21 => {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1360., 955.)));
                    self.page = Page::Graph;
                    self.prefs.compact = false;
                }
                22 => {
                    self.page = Page::GraphIndex;
                }
                23 => {
                    self.page = Page::Home;
                }
                24 => {
                    self.page = Page::Graph;
                    self.explorer.qa_mode(true);
                }
                25 => {
                    self.explorer.qa_mode(false);
                }
                26 => {
                    self.page = Page::GraphIndex;
                    if let Some(r) = self.repos.iter().find(|r| {
                        r.copies.first().is_some_and(|l| {
                            l.heads.get(&l.branch).is_some_and(|oid| {
                                gitluneo::local::history(&l.path, oid).is_ok_and(|commits| {
                                    commits.iter().any(|c| c.parents.len() > 1)
                                })
                            })
                        })
                    }) {
                        self.open_repository(r.key.clone());
                    }
                }
                27 => {
                    self.explorer.qa_mode(false);
                }
                28..=30 if self.prefs.offline => {
                    if self.qa.phase == 28 {
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(940., 640.)));
                        self.page = Page::Settings;
                    }
                    self.updates.preview((self.qa.phase - 28) as u8);
                }
                28 if !self.prefs.offline => {
                    self.page = Page::GraphIndex;
                    if let Some(r) = self
                        .repos
                        .iter()
                        .filter(|r| !r.on_pc() && r.branch_count > 0)
                        .max_by_key(|r| r.branch_count)
                    {
                        self.open_repository(r.key.clone());
                    }
                }
                29 if !self.prefs.offline => {
                    if let Some(repo) = self.current().cloned() {
                        self.explorer.depth += 80;
                        self.fetch_history(&repo, true);
                    }
                }
                30 if !self.prefs.offline => {
                    self.explorer.qa_mode(true);
                }
                31 if self.prefs.offline => {
                    self.updates = update::Updater::default();
                    self.page = Page::Notifications;
                }
                32 if self.prefs.offline => {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1250., 810.)));
                    self.prefs.alerts.keep_running = true;
                    self.prefs.alerts.failures = true;
                    self.inbox.sample(&self.prefs);
                    self.inbox.open_mini = true;
                }
                33 if self.prefs.offline => {
                    self.accounts = Some(account::Picker::privacy(&self.work, false));
                }
                _ => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }
}
