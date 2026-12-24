use crate::{github, local, model::*};

use notify::{RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

pub enum Request {
    Accounts,
    Connect(crate::auth::SignIn),
    SetWrite(String, bool),
    Forget(String, bool),
    Sync(String),
    Focus(String),
    Checks(String, CheckList),
    Failures {
        account: String,
        repo: String,
        etag: Option<String>,
        ticket: u64,
    },
    Previews(String, Vec<github::Preview>),
    Reset,
}
pub enum Task {
    Notified,
    Background(bool),
    Preview(Vec<(u64, PathBuf, String)>),
    Scan(Vec<PathBuf>),
    Refresh(Vec<PathBuf>),
    Compare(String, PathBuf, Vec<(String, String, String)>),
    Create(PathBuf, String, String),
}
pub type SyncResult = Result<(String, Vec<Remote>, bool), String>;

pub enum Event {
    Accounts(Result<Vec<String>, String>, bool),
    Sync(SyncResult),
    AccessChanged(Result<bool, String>),
    Focus(String, Result<Remote, String>),
    Scan(Vec<PathBuf>, Vec<Local>, usize, usize),
    Update(Local),
    Refs(Local),
    Delta(String, HashMap<String, State>),
    Created(Result<String, String>),
    HistoryPart(u64, crate::history::Piece),
    HistoryDone(u64, Option<String>),
    Operation(Outcome),
    Checks(String, CheckList, Result<Vec<Link>, String>),
    Failures(u64, String, Result<Option<github::FailurePage>, ()>),
    Previews(Vec<(u64, LineStats)>),
    Folder(PathBuf),
    Error(String),
}
#[derive(Clone)]
pub struct Port(Sender<Event>, egui::Context);
impl Port {
    pub fn send(&self, event: Event) {
        if self.0.send(event).is_ok() {
            self.1.request_repaint();
        }
    }
}

pub struct Outcome {
    pub result: Result<String, String>,
    pub local: Option<PathBuf>,
    pub remote: Option<String>,
}
pub struct Workers {
    pub loader: crate::loader::Loader,
    pub tx: Sender<Request>,
    pub disk: Arc<Sender<Task>>,
    pub rx: Receiver<Event>,
    pub port: Port,
}
impl Workers {
    pub fn start(ctx: &egui::Context) -> Self {
        let (send, rx) = mpsc::channel();
        let port = Port(send, ctx.clone());
        let (tx, net) = mpsc::channel();
        let (disk, local) = mpsc::channel();
        let out = port.clone();
        let session = Session::default();
        let loader = crate::loader::Loader::new(session.clone());
        thread::spawn(move || network(net, out, session));
        let out = port.clone();
        let disk = Arc::new(disk);
        let wake = Arc::downgrade(&disk);
        thread::spawn(move || files(local, out, wake));
        Self {
            tx,
            disk,
            rx,
            port,
            loader,
        }
    }
    pub fn choose(&self) {
        let out = self.port.clone();
        thread::spawn(move || {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title(tr!("Git projects folder", "Dossier de projets Git"))
                .pick_folder()
            {
                out.send(Event::Folder(folder));
            }
        });
    }
}
/// Both network workers reuse one reqwest client (and its connection pool).
/// Only worker threads touch the lock. Never hold it during a GitHub request.
#[derive(Clone, Default)]
pub(crate) struct Session(std::sync::Arc<std::sync::Mutex<Option<(String, github::Api)>>>);
impl Session {
    pub(crate) fn connect(&self, user: &str) -> anyhow::Result<github::Api> {
        let mut cached = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((account, api)) = cached.as_ref()
            && user == account
        {
            return Ok(api.clone());
        }
        let api = github::Api::new(user)?;
        *cached = Some((user.into(), api.clone()));
        Ok(api)
    }
    fn replace(&self, client: Option<(String, github::Api)>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = client;
    }
}
fn network(net: Receiver<Request>, out: Port, session: Session) {
    let mut user = String::new();
    for job in net {
        match job {
            Request::Reset => {
                session.replace(None);
                user.clear();
            }
            Request::Forget(account, all) => {
                session.replace(None);
                user.clear();
                if let Err(e) = crate::auth::forget(&account, all) {
                    out.send(Event::Error(e.to_string()));
                }
            }
            Request::Accounts => {
                let accounts = github::accounts().map_err(|e| e.to_string());
                out.send(Event::Accounts(accounts, crate::git_cmd::manager().is_ok()));
            }
            Request::SetWrite(account, write) => {
                let result = (|| -> anyhow::Result<()> {
                    let mut grant = crate::auth::load(&account)?;
                    grant.write = write;
                    crate::auth::save(&account, &grant)
                })();
                session.replace(None);
                out.send(Event::AccessChanged(
                    result.map(|()| write).map_err(|e| e.to_string()),
                ));
            }
            Request::Sync(_) | Request::Connect(_) => {
                let result = (|| -> anyhow::Result<_> {
                    let (api, account, grant) = match job {
                        Request::Connect(flow) => {
                            let (expected, grant) = flow.start()?;
                            flow.check()?;
                            let (api, name) = github::Api::from_grant(&grant)?;
                            flow.check()?;
                            anyhow::ensure!(
                                expected.eq_ignore_ascii_case(&name),
                                tr!(
                                    "Git and GitHub returned different accounts.",
                                    "Les comptes Git et GitHub ne correspondent pas."
                                )
                            );
                            (api, name, Some((flow, grant)))
                        }
                        Request::Sync(account) => {
                            anyhow::ensure!(
                                !account.is_empty(),
                                tr!("Choose a GitHub account.", "Choisis un compte GitHub.")
                            );
                            let api = session.connect(&account)?;
                            (api, account, None)
                        }
                        _ => unreachable!(),
                    };
                    let (login, remotes) = api.index()?;
                    anyhow::ensure!(
                        account.eq_ignore_ascii_case(&login),
                        tr!(
                            "The active GitHub account changed. Check your selection.",
                            "Le compte GitHub actif a changé. Vérifie ton choix."
                        )
                    );
                    // A failed login must not replace a previously working credential.
                    if let Some((flow, grant)) = grant {
                        flow.check()?;
                        crate::auth::save(&login, &grant)?;
                    }
                    let write = api.write;
                    user = login.clone();
                    session.replace(Some((user.clone(), api)));
                    Ok((login, remotes, write))
                })();
                if result.is_err() {
                    session.replace(None);
                }
                out.send(Event::Sync(result.map_err(|e| e.to_string())));
            }
            Request::Focus(repo) => {
                let res = session
                    .connect(&user)
                    .and_then(|client| client.focused(&repo));
                out.send(Event::Focus(repo, res.map_err(|e| e.to_string())));
            }
            Request::Failures {
                account,
                repo,
                etag,
                ticket,
            } => {
                let page = if account == user && !user.is_empty() {
                    session
                        .connect(&user)
                        .and_then(|client| client.failed_runs(&repo, etag.as_deref()))
                        .map_err(|_| ())
                } else {
                    Err(())
                };
                out.send(Event::Failures(ticket, repo, page));
            }
            Request::Previews(account, rows) => {
                let data = if account == user && !user.is_empty() {
                    session
                        .connect(&user)
                        .and_then(|client| client.previews(&rows))
                        .ok()
                } else {
                    None
                };
                out.send(Event::Previews(github::alerts::preview_results(
                    &rows,
                    data.as_ref(),
                )));
            }
            Request::Checks(repo, list) => {
                let res = session
                    .connect(&user)
                    .and_then(|client| client.checks(&repo, list));
                out.send(Event::Checks(repo, list, res.map_err(|e| e.to_string())));
            }
        }
    }
}

fn ignored_event(path: &std::path::Path) -> bool {
    let mut parts = path.components();
    let mut generated = false;
    while let Some(c) = parts.next() {
        match c.as_os_str().to_str() {
            Some(".git") => {
                // Ref names can contain segments such as "target" and
                // "dist". Evaluate metadata separately from working files.
                let relative = parts.as_path();
                // Windows also emits a modification of the parent directory
                // for each temporary file. Ignore these duplicate notifications
                // but keep .git pointer files used by linked worktrees.
                if (relative.as_os_str().is_empty() || relative.starts_with("refs"))
                    && path.is_dir()
                {
                    return true;
                }
                if relative.extension().is_some_and(|ext| ext == "lock") {
                    return true;
                }
                // Temporary files, object transfers and the reflog don't
                // change branch positions. A completed fetch or commit
                // updates the final ref, packed-refs, HEAD or the index.
                return matches!(
                    parts.next().and_then(|v| v.as_os_str().to_str()),
                    Some(
                        "objects"
                            | "logs"
                            | "hooks"
                            | "lfs"
                            | "rr-cache"
                            | "COMMIT_EDITMSG"
                            | "FETCH_HEAD"
                            | "ORIG_HEAD"
                            | "MERGE_MSG"
                            | "SQUASH_MSG"
                            | "gc.log"
                    )
                );
            }
            Some("target" | "node_modules" | ".cache" | "dist") => generated = true,
            _ => {}
        }
    }
    generated
}

#[test]
fn watched_refs_take_precedence_over_generated_folder_names() {
    use std::path::Path;
    for ignored in [
        "repo/target/debug/foo.exe",
        "repo/node_modules/a/index.js",
        "repo/.git/index.lock",
        "repo/.git/refs/remotes/origin/feature.lock",
        "repo/.git/logs/refs/heads/main",
        "repo/.git/objects/pack/pack-id.pack",
        "repo/.git/FETCH_HEAD",
    ] {
        assert!(ignored_event(Path::new(ignored)), "{ignored}");
    }
    for relevant in [
        "repo/.git/refs/remotes/origin/feature/target",
        "repo/.git/refs/heads/objects/dist/feature",
        "repo/.git/HEAD",
        "repo/.git/index",
        "repo/.git/packed-refs",
        "repo/.git/config",
        "repo/objects/data.txt",
        "repo/manifest.lock",
    ] {
        assert!(!ignored_event(Path::new(relevant)), "{relevant}");
    }
}
/// In the tray, watch just HEAD, packed refs and loose refs. Watching entire
/// worktrees (especially build output) causes needless Windows wake-ups.
type Watches = HashMap<PathBuf, Vec<PathBuf>>;

fn watch_targets(root: &std::path::Path, sleeping: bool) -> Vec<(PathBuf, RecursiveMode)> {
    use RecursiveMode::{NonRecursive, Recursive};
    if !sleeping {
        return vec![(root.to_owned(), Recursive)];
    }
    let Ok(repo) = git2::Repository::open(root) else {
        return vec![];
    };
    let common = repo.commondir();
    let mut dirs = vec![
        (common.to_owned(), NonRecursive),
        (common.join("refs"), Recursive),
    ];
    if repo.path() != common {
        dirs.push((repo.path().to_owned(), NonRecursive));
    }
    dirs
}

fn watch(
    watcher: Option<&mut notify::RecommendedWatcher>,
    watched: &mut Watches,
    roots: &HashSet<PathBuf>,
    sleeping: bool,
) -> usize {
    let Some(w) = watcher else { return roots.len() };
    for dir in watched.keys() {
        let _ = w.unwatch(dir);
    }
    watched.clear();
    let mut missing = 0;
    for root in roots {
        let dirs = watch_targets(root, sleeping);
        let mut complete = !dirs.is_empty();
        for (dir, mode) in dirs {
            if !watched.contains_key(&dir) && w.watch(&dir, mode).is_err() {
                complete = false;
                continue;
            }
            watched.entry(dir).or_default().push(root.clone());
        }
        missing += usize::from(!complete);
    }
    missing
}

fn relevant_in_tray(path: &std::path::Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some("HEAD" | "packed-refs" | "config" | "config.worktree")
    ) || path.ancestors().any(|dir| dir.ends_with("refs"))
}

fn files(rx: Receiver<Task>, out: Port, wake: Weak<Sender<Task>>) {
    // A build can generate thousands of file events per second. Bound the queue
    // and invalidate the watched set once if the queue ever overflows.
    let (send, events) = mpsc::sync_channel(1024);
    let overflow = Arc::new(AtomicBool::new(false));
    let full = overflow.clone();
    let pending = Arc::new(AtomicBool::new(false));
    let queued = pending.clone();
    let tray = Arc::new(AtomicBool::new(false));
    let quiet = tray.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let mut changed = false;
        if let Ok(e) = event
            && !matches!(e.kind, notify::EventKind::Access(_))
        {
            for path in e.paths {
                if (quiet.load(Ordering::Relaxed) && !relevant_in_tray(&path))
                    || ignored_event(&path)
                {
                    continue;
                }
                changed = true;
                if send.try_send(path).is_err() {
                    full.store(true, Ordering::Release);
                    break;
                }
            }
        }
        // Keep at most one wake-up in the command queue. A weak sender allows
        // the worker and its watched handles to shut down with the application.
        if changed
            && !queued.swap(true, Ordering::AcqRel)
            && let Some(tx) = wake.upgrade()
        {
            let _ = tx.send(Task::Notified);
        }
    })
    .ok();
    let mut roots_seen = HashSet::<PathBuf>::new();
    let mut watched = Watches::new();
    let mut sleeping = false;
    let mut dirty = HashSet::<PathBuf>::new();
    let cooldown = Duration::from_millis(420);
    let mut last = Instant::now();
    loop {
        let task = if dirty.is_empty() {
            rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(cooldown.saturating_sub(last.elapsed()))
        };
        match task {
            Ok(Task::Notified) => pending.store(false, Ordering::Release),
            Ok(Task::Background(value)) => {
                if sleeping != value {
                    sleeping = value;
                    tray.store(sleeping, Ordering::Relaxed);
                    watch(watcher.as_mut(), &mut watched, &roots_seen, sleeping);
                    // Reconcile changes during the short interval between watches.
                    dirty.extend(roots_seen.iter().cloned());
                }
            }
            Ok(Task::Refresh(paths)) => {
                dirty.extend(paths);
            }
            Ok(Task::Scan(roots)) => {
                let (paths, skipped) = local::discover(&roots);
                let mut entries = vec![];
                let mut errors = 0;
                for path in paths {
                    match local::inspect(&path) {
                        Ok(item) => entries.push(item),
                        Err(_) => errors += 1,
                    }
                }
                roots_seen = entries.iter().map(|l| l.path.clone()).collect();
                let missing = watch(watcher.as_mut(), &mut watched, &roots_seen, sleeping);
                dirty.clear();
                out.send(Event::Scan(roots, entries, errors + skipped, missing));
            }
            Ok(Task::Preview(items)) => {
                let mut results = Vec::new();
                for (id, path, hash) in items {
                    let stats = git2::Repository::open(path)
                        .ok()
                        .and_then(|repo| local::line_stats(&repo, &hash).ok())
                        .unwrap_or(LineStats::Unavailable);
                    results.push((id, stats));
                }
                out.send(Event::Previews(results));
            }
            Ok(Task::Compare(key, path, pairs)) => {
                if let Ok(delta) = local::compare(&path, &pairs) {
                    out.send(Event::Delta(key, delta));
                }
            }
            Ok(Task::Create(path, name, oid)) => {
                let res = local::create_branch(&path, &name, &oid);
                out.send(Event::Created(res.map(|_| name).map_err(|e| e.to_string())));
                dirty.insert(path);
            }

            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => (),
        }
        if overflow.swap(false, Ordering::AcqRel) {
            dirty.extend(roots_seen.iter().cloned());
        }
        for path in events.try_iter().take(1024) {
            if let Some(roots) = path.ancestors().find_map(|dir| watched.get(dir)) {
                dirty.extend(roots.iter().cloned());
            }
        }
        if !dirty.is_empty() && last.elapsed() >= cooldown {
            for path in dirty.drain() {
                if let Ok(data) = local::inspect_git(&path, !sleeping) {
                    out.send(if sleeping {
                        Event::Refs(data)
                    } else {
                        Event::Update(data)
                    });
                }
            }
            last = Instant::now();
        }
    }
}
