//! In-memory activity for the Windows tray. Only preferences are persisted.
use super::*;
use gitluneo::github::{FailurePage, Preview};
use std::collections::{HashSet, VecDeque};

mod settings;
#[cfg(test)]
mod tests;
mod ui;
mod watch;

pub(super) use ui::Mini;
use watch::Watch;

const LIMIT: usize = 60;
const GROUP: Duration = Duration::from_millis(1500);
const COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub(super) enum Kind {
    Remote(String),
    Local(PathBuf),
    Pull(u64),
    Failure(u64),
    Release,
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    id: u64,
    at: i64,
    unread: bool,
    kind: Kind,
    key: String,
    project: String,
    detail: String,
    oid: Option<String>,
    lines: Option<LineStats>,
}

impl Item {
    fn new(kind: Kind, project: &str, detail: &str, at: i64) -> Self {
        Self {
            id: 0,
            at,
            unread: false,
            kind,
            key: project.to_ascii_lowercase(),
            project: project.to_owned(),
            detail: detail.to_owned(),
            oid: None,
            lines: None,
        }
    }

    fn remote(change: &Change) -> Self {
        let mut item = Self::new(
            Kind::Remote(change.what.clone()),
            &change.full,
            &change.branch,
            change.at,
        );
        item.oid.clone_from(&change.tip);
        item
    }

    fn local(local: &Local, branch: &str, oid: &str, at: i64) -> Self {
        let label = local.origin.clone().unwrap_or_else(|| {
            local
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
        let mut item = Self::new(Kind::Local(local.path.clone()), &label, branch, at);
        item.key = local.key();
        item.oid = Some(oid.to_owned());
        item
    }

    fn enabled(&self, prefs: &Settings) -> bool {
        let a = &prefs.alerts;
        if matches!(self.kind, Kind::Release) {
            return a.releases;
        }
        if a.favorites_only && !prefs.stars.contains(&self.key) {
            return false;
        }
        match &self.kind {
            Kind::Local(_) => a.local,
            Kind::Pull(_) => a.pulls,
            Kind::Failure(_) => a.failures,
            Kind::Remote(what) => match what.as_str() {
                "branch_updated" | "Branche mise à jour" | "update" => a.pushes,
                _ => a.branches,
            },
            Kind::Release => a.releases,
        }
    }

    fn label(&self) -> (&'static str, C, &str) {
        match &self.kind {
            Kind::Remote(what) => extra::activity_label(what),
            Kind::Local(_) => (ic::GIT_COMMIT, ACCENT, tr!("Local commit", "Commit local")),
            Kind::Pull(_) => (
                ic::GIT_PULL_REQUEST,
                palette(1),
                tr!("New pull request", "Nouvelle pull request"),
            ),
            Kind::Failure(_) => (
                ic::X_CIRCLE,
                RED,
                tr!("Workflow failed", "Échec du workflow"),
            ),
            Kind::Release => (
                ic::DOWNLOAD_SIMPLE,
                MINT,
                tr!("Update available", "Mise à jour disponible"),
            ),
        }
    }

    fn subtitle(&self) -> String {
        let label = self.label().2;
        if self.detail.is_empty() {
            label.into()
        } else {
            format!("{label}   {}", self.detail)
        }
    }
}

#[derive(Default)]
pub(super) struct Inbox {
    entries: VecDeque<Item>,
    serial: u64,
    // Group bursts from a single sync without delaying the moon indicator.
    pending: Option<(u64, Instant)>,
    last_balloon: Option<Instant>,
    watch: Watch,
    // Wait for this session's first successful sync. A cached login alone
    // doesn't imply that the network worker has authenticated yet.
    connected: bool,
    last_version: Option<String>,
    pub open_mini: bool,
    pub test_alert: bool,
    pub hide: bool,
    pub tray_available: bool,
    pub popup_open: bool,
    pub sleeping: bool,
}

impl Inbox {
    fn record(&mut self, prefs: &Settings, mut item: Item, unread: bool) {
        if !item.enabled(prefs) {
            return;
        }
        self.serial += 1;
        item.id = self.serial;
        item.unread = unread;
        if unread && prefs.alerts.desktop {
            let due = Instant::now() + GROUP;
            let due = self
                .last_balloon
                .map_or(due, |last| due.max(last + COOLDOWN));
            self.pending.get_or_insert((item.id, due));
        }
        if unread {
            self.entries.push_front(item);
        } else {
            // Insert a newly discovered repository's baseline by date, without
            // evicting newer events or sorting the full workspace.
            let position = self
                .entries
                .iter()
                .position(|row| row.at <= item.at)
                .unwrap_or(self.entries.len());
            if position < LIMIT {
                self.entries.insert(position, item);
            }
        }
        self.entries.truncate(LIMIT);
    }

    /// The cache is context, never a set of new notifications.
    pub fn seed(&mut self, prefs: &Settings, snap: &Snapshot) {
        let recent: Vec<_> = snap
            .changes
            .iter()
            .map(Item::remote)
            .filter(|item| item.enabled(prefs))
            .take(LIMIT)
            .collect();
        for row in recent.into_iter().rev() {
            self.record(prefs, row, false);
        }
        if prefs.alerts.local {
            for local in &snap.locals {
                self.discovered(prefs, local);
            }
        }
    }

    #[cfg(feature = "qa")]
    pub fn sample(&mut self, prefs: &Settings) {
        self.reset();
        for (i, (kind, repo, detail, stats)) in [
            (
                Kind::Remote("branch_created".into()),
                "atelier/mixlab",
                "feat/reverb",
                None,
            ),
            (Kind::Failure(31), "atelier/audio-core", "Windows", None),
            (
                Kind::Local(PathBuf::from("Sonate")),
                "atelier/sonate",
                "feat/mixer",
                Some((84, 21)),
            ),
            (Kind::Pull(42), "atelier/palette", "#42", None),
            (
                Kind::Remote("branch_updated".into()),
                "atelier/sonate",
                "main",
                Some((28, 6)),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let mut row = Item::new(kind, repo, detail, now() - [2800, 1100, 550, 180, 40][i]);
            row.lines = stats.map(|(added, removed)| LineStats::Known { added, removed });
            self.record(prefs, row, i >= 3);
        }
    }

    pub fn reset(&mut self) {
        self.entries.clear();
        self.pending = None;
        self.last_balloon = None;
        self.watch.clear();
        self.connected = false;
        self.test_alert = false;
        self.open_mini = false;
        self.last_version = None;
        // Never reuse an ID while an old preview or Actions request is in flight.
    }

    pub fn restrict(&mut self, prefs: &Settings, snap: &Snapshot) {
        let remote: HashSet<_> = snap.remotes.iter().map(|r| r.full.as_str()).collect();
        self.entries.retain_mut(|entry| {
            // Changing filters shouldn't destroy the history or cause replay.
            if !entry.enabled(prefs) {
                entry.unread = false;
            }
            match &entry.kind {
                Kind::Local(path) => snap
                    .locals
                    .iter()
                    .any(|l| l.path == *path && l.key() == entry.key),
                Kind::Release => true,
                _ => remote.contains(entry.project.as_str()),
            }
        });
        if !prefs.alerts.desktop {
            self.pending = None;
        }
        if prefs.offline {
            self.connected = false;
        }
        self.watch.restrict(prefs, &remote);
    }

    pub fn unread(&self) -> usize {
        self.entries.iter().filter(|e| e.unread).count()
    }

    pub fn mark_read(&mut self) {
        for entry in &mut self.entries {
            entry.unread = false;
        }
        self.pending = None;
    }

    pub fn pending_at(&self) -> Option<Instant> {
        self.pending.map(|(_, at)| at)
    }

    pub fn balloon(&mut self, prefs: &Settings, quiet: bool, at: Instant) -> Option<String> {
        if std::mem::take(&mut self.test_alert) {
            return Some(
                tr!(
                    "Your GitLuneo notifications are working.",
                    "Tes notifications GitLuneo fonctionnent."
                )
                .into(),
            );
        }
        let (first, due) = self.pending?;
        if quiet || !prefs.alerts.desktop {
            self.pending = None;
            return None;
        }
        if at < due {
            return None;
        }
        self.pending = None;
        let mut items = self
            .entries
            .iter()
            .filter(|i| i.id >= first && i.unread && i.enabled(prefs));
        let item = items.next()?;
        let n = 1 + items.count();
        self.last_balloon = Some(at);
        Some(if n > 1 {
            tr_format!(
                "{n} new events. Open the mini dashboard for details.",
                "{n} nouveautés. Ouvre le mini-tableau de bord pour les consulter."
            )
        } else if prefs.alerts.details || matches!(item.kind, Kind::Release) {
            format!("{}\n{}", item.project, item.subtitle())
        } else {
            tr_format!(
                "{}. Open GitLuneo for details.",
                "{}. Ouvre GitLuneo pour en savoir plus.",
                item.label().2
            )
        })
    }

    pub fn discovered(&mut self, prefs: &Settings, local: &Local) {
        if let Some(oid) = local.heads.get(&local.newest_branch)
            && local.updated > 0
        {
            self.record(
                prefs,
                Item::local(local, &local.newest_branch, oid, local.updated),
                false,
            );
        }
    }

    pub fn local_change(&mut self, prefs: &Settings, remotes: &[Remote], old: &Local, new: &Local) {
        if !prefs.alerts.local || old.origin != new.origin || old.path != new.path {
            return;
        }
        let github = new
            .origin
            .as_ref()
            .and_then(|origin| remotes.iter().find(|r| r.full.eq_ignore_ascii_case(origin)));
        for (branch, oid) in &new.heads {
            if old.heads.get(branch) == Some(oid)
                || new.tracking.get(branch) == Some(oid)
                || github.and_then(|r| r.heads.get(branch)) == Some(oid)
                || (!old.heads.contains_key(branch) && old.heads.values().any(|v| v == oid))
            {
                continue;
            }
            self.record(prefs, Item::local(new, branch, oid, now()), true);
        }
    }

    pub fn replace_remote(
        &mut self,
        prefs: &Settings,
        snap: &mut Snapshot,
        login: String,
        remotes: Vec<Remote>,
        connecting: bool,
    ) {
        self.connected = !prefs.offline;
        let announce = !connecting && snap.synced != 0 && snap.login == login;
        let mut pulls = Vec::new();
        if announce && prefs.alerts.pulls {
            let previous: HashMap<_, _> =
                snap.remotes.iter().map(|r| (r.full.as_str(), r)).collect();
            for repo in &remotes {
                let Some(before) = previous
                    .get(repo.full.as_str())
                    .and_then(|r| r.recent_pulls.as_ref())
                else {
                    continue;
                };
                let highest = before.iter().copied().max().unwrap_or(0);
                if let Some(numbers) = &repo.recent_pulls {
                    for &number in numbers.iter().rev().filter(|&&n| n > highest) {
                        pulls.push(Item::new(
                            Kind::Pull(number),
                            &repo.full,
                            &format!("#{number}"),
                            now(),
                        ));
                    }
                }
            }
        }
        let added = snap.replace_remote(login, remotes);
        self.restrict(prefs, snap);
        if announce {
            for change in snap.changes[..added].iter().rev() {
                self.record(prefs, Item::remote(change), true);
            }
            for item in pulls {
                self.record(prefs, item, true);
            }
        }
    }

    pub fn release(&mut self, prefs: &Settings, version: Option<&str>) {
        if self.last_version.as_deref() == version {
            return;
        }
        self.entries
            .retain(|entry| !matches!(entry.kind, Kind::Release));
        self.last_version = version.map(str::to_owned);
        if let Some(tag) = version {
            self.record(
                prefs,
                Item::new(Kind::Release, "GitLuneo", tag, now()),
                true,
            );
        }
    }

    pub fn previews(&mut self, lines: Vec<(u64, LineStats)>) {
        for (id, stats) in lines {
            if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                entry.lines = Some(stats);
            }
        }
    }
}

impl App {
    pub(super) fn set_background(&mut self, sleeping: bool) {
        if self.inbox.sleeping == sleeping {
            return;
        }
        self.inbox.sleeping = sleeping;
        let _ = self.work.disk.send(Task::Background(sleeping));
        if !sleeping && matches!(self.page, Page::Graph | Page::Detail) {
            self.compare();
        }
    }

    pub(super) fn alerts_changed(&mut self) {
        self.inbox.restrict(&self.prefs, &self.snap);
        self.save();
    }

    fn preview_rows(&mut self, ids: &[u64]) {
        let mut local = vec![];
        let mut remote = vec![];
        for item in self
            .inbox
            .entries
            .iter_mut()
            .filter(|e| e.lines.is_none() && ids.contains(&e.id))
        {
            let Some(oid) = &item.oid else {
                continue;
            };
            match &item.kind {
                Kind::Local(path) => local.push((item.id, path.clone(), oid.clone())),
                Kind::Remote(_)
                    if self.inbox.connected
                        && !self.prefs.offline
                        && !self.snap.login.is_empty()
                        && self.accounts.is_none()
                        && remote.len() < 8 =>
                {
                    remote.push(Preview {
                        id: item.id,
                        repo: item.project.clone(),
                        oid: oid.clone(),
                    });
                }
                _ => continue,
            }
            item.lines = Some(LineStats::Pending);
        }
        if !local.is_empty() {
            let _ = self.work.disk.send(Task::Preview(local));
        }
        if !remote.is_empty() {
            let _ = self
                .work
                .tx
                .send(Request::Previews(self.snap.login.clone(), remote));
        }
    }

    pub(super) fn follow_notice(&mut self, id: u64) {
        let Some(entry) = self.inbox.entries.iter_mut().find(|e| e.id == id) else {
            return;
        };
        entry.unread = false;
        let item = entry.clone();
        match item.kind {
            Kind::Release => self.updates.show_offer(),
            Kind::Local(path) => {
                let Some((repo, copy)) =
                    self.repos
                        .iter()
                        .find(|r| r.key == item.key)
                        .and_then(|repo| {
                            repo.copies
                                .iter()
                                .position(|l| l.path == path)
                                .map(|copy| (repo.clone(), copy))
                        })
                else {
                    return;
                };
                self.select(repo.key.clone());
                self.copy = copy;
                self.compare();
                if let Some(b) = self
                    .current_branches
                    .iter()
                    .find(|b| b.name == item.detail && b.local.is_some())
                    .cloned()
                {
                    self.history_for(&repo, &b, true);
                } else {
                    self.show_graph(&repo, Page::Activity, None);
                }
            }
            Kind::Remote(_) => self.open_change(&item.project, &item.detail, item.oid.as_deref()),
            Kind::Pull(_) | Kind::Failure(_) => {
                if let Some(url) = github_link(&item) {
                    self.open(url);
                }
            }
        }
    }
}

fn github_link(item: &Item) -> Option<String> {
    gitluneo::ops::valid_repo(&item.project).ok()?;
    let suffix = match item.kind {
        Kind::Pull(n) => format!("pull/{n}"),
        Kind::Failure(n) => format!("actions/runs/{n}"),
        _ => return None,
    };
    Some(format!("https://github.com/{}/{suffix}", item.project))
}
