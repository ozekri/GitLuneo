use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
};

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub roots: Vec<PathBuf>,
    pub stars: HashSet<String>,
    pub offline: bool,
    pub account: String,
    pub onboarded: bool,
    // Pre-0.4.4 profiles never opt in to Credential Manager implicitly.
    pub gcm: bool,
    pub language: Option<crate::i18n::Language>,
    pub editor: crate::editor::Editor,
    pub compact: bool,
    pub auto_updates: Option<bool>,
    pub alerts: Alerts,
}

/// Settings only. Notification bodies and unread flags never go to disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub keep_running: bool,
    pub desktop: bool,
    pub details: bool,
    pub favorites_only: bool,
    pub pushes: bool,
    pub branches: bool,
    pub local: bool,
    pub pulls: bool,
    pub failures: bool,
    pub releases: bool,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            keep_running: false,
            desktop: true,
            details: false,
            favorites_only: false,
            pushes: true,
            branches: true,
            local: true,
            pulls: true,
            // Only Actions requires additional background HTTP requests.
            failures: false,
            releases: true,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Remote {
    pub full: String,
    pub private: bool,
    pub archived: bool,
    pub fork: bool,
    pub language: String,
    pub color: String,
    pub default_branch: String,
    pub pushed: i64,
    pub prs: u32,
    /// None means an older snapshot without a PR baseline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_pulls: Option<Vec<u64>>,
    pub heads: BTreeMap<String, String>,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
    pub path: PathBuf,
    pub origin: Option<String>,
    pub branch: String,
    pub modified: Option<usize>,
    pub newest_branch: String,
    pub updated: i64,
    pub heads: BTreeMap<String, String>,
    pub tracking: BTreeMap<String, String>,
    pub git_dir: PathBuf,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub login: String,
    pub synced: i64,
    pub remotes: Vec<Remote>,
    pub locals: Vec<Local>,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub at: i64,
    pub full: String,
    pub branch: String,
    pub what: String,
    #[serde(default)]
    pub tip: Option<String>,
}

impl Snapshot {
    /// Returns the number of new events prepended, without relying on clock resolution.
    pub fn replace_remote(&mut self, login: String, remotes: Vec<Remote>) -> usize {
        let at = now();
        let mut added = 0;
        if self.login != login {
            self.changes.clear();
        } else if self.synced != 0 {
            let previous: HashMap<_, _> = self.remotes.iter().map(|r| (&r.full, r)).collect();
            let mut changes = vec![];
            for repo in &remotes {
                let mut push = |b: &str, what: &str| {
                    changes.push(Change {
                        at,
                        full: repo.full.clone(),
                        branch: b.to_owned(),
                        what: what.to_owned(),
                        tip: repo
                            .heads
                            .get(b)
                            .or_else(|| previous.get(&repo.full).and_then(|r| r.heads.get(b)))
                            .cloned(),
                    })
                };
                if let Some(old) = previous.get(&repo.full) {
                    for (name, oid) in &repo.heads {
                        match old.heads.get(name) {
                            None => push(name, "branch_created"),
                            Some(before) if before != oid => push(name, "branch_updated"),
                            _ => (),
                        }
                    }
                    for name in old.heads.keys().filter(|n| !repo.heads.contains_key(*n)) {
                        push(name, "branch_deleted");
                    }
                } else {
                    push("", "repository_added");
                }
            }
            added = changes.len().min(500);
            let visible: HashSet<_> = remotes.iter().map(|r| r.full.as_str()).collect();
            changes.append(&mut self.changes);
            changes.retain(|c| visible.contains(c.full.as_str()));
            changes.truncate(500);
            self.changes = changes;
        }
        self.login = login;
        self.synced = at;
        self.remotes = remotes;
        added
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Local,
    Cloud,
    Equal,
    Different,
    Unconfirmed,
    Delta(usize, usize),
}

#[derive(Clone, Debug)]
pub struct Branch {
    pub name: String,
    pub local: Option<String>,
    pub remote: Option<String>,
    /// Read-only origin position if it differs from GitHub or is all we have.
    pub tracking: Option<String>,
    pub state: State,
}

impl Branch {
    pub fn tracking_only(&self) -> bool {
        self.tracking.is_some() && self.local.is_none() && self.remote.is_none()
    }
}

#[derive(Clone, Default, Debug)]
pub struct Repo {
    pub key: String,
    pub name: String,
    pub owner: String,
    pub remote: Option<Remote>,
    pub copies: Vec<Local>,
    pub updated: i64,
    pub search: String,
    pub branch_count: usize,
    pub attention: bool,
}

impl Repo {
    pub fn branches(&self, copy: usize) -> Vec<Branch> {
        let local = self.copies.get(copy);
        let mut heads = BTreeMap::<&str, Branch>::new();
        if let Some(r) = &self.remote {
            for (name, oid) in &r.heads {
                heads.insert(
                    name,
                    Branch {
                        name: name.clone(),
                        remote: Some(oid.clone()),
                        local: None,
                        tracking: None,
                        state: State::Cloud,
                    },
                );
            }
        }
        if let Some(l) = local {
            for (name, oid) in &l.heads {
                let row = heads.entry(name).or_insert_with(|| Branch {
                    name: name.clone(),
                    remote: None,
                    local: None,
                    tracking: None,
                    state: State::Local,
                });
                row.local = Some(oid.clone());
                row.state = match &row.remote {
                    Some(other) if other == oid => State::Equal,
                    Some(_) => State::Different,
                    None if l.origin.is_some() && self.remote.is_none() => State::Unconfirmed,
                    None => State::Local,
                };
            }
            for (name, oid) in &l.tracking {
                let row = heads.entry(name).or_insert_with(|| Branch {
                    name: name.clone(),
                    remote: None,
                    local: None,
                    tracking: None,
                    state: State::Unconfirmed,
                });
                if row.remote.as_ref() != Some(oid) {
                    row.tracking = Some(oid.clone());
                }
            }
        }
        let mut branches: Vec<_> = heads.into_values().collect();
        branches.sort_by_key(|b| {
            if local.is_some_and(|l| l.branch == b.name) {
                0
            } else if self
                .remote
                .as_ref()
                .is_some_and(|r| r.default_branch == b.name)
            {
                1
            } else if b.local.is_some() {
                2
            } else if b.remote.is_some() {
                3
            } else {
                4
            }
        });
        branches
    }

    /// Number of independently selectable references in the graph.
    pub fn reference_count(&self, copy: usize) -> usize {
        let remote = self.remote.as_ref().map(|r| &r.heads);
        let server_count = remote.map_or(0, BTreeMap::len);
        let Some(l) = self.copies.get(copy) else {
            return server_count;
        };
        server_count
            + l.heads.len()
            + l.tracking
                .iter()
                .filter(|(name, oid)| remote.and_then(|m| m.get(*name)) != Some(*oid))
                .count()
    }

    pub fn on_pc(&self) -> bool {
        !self.copies.is_empty()
    }
    pub fn full(&self) -> &str {
        self.remote.as_ref().map_or(&self.name, |r| &r.full)
    }
}

impl Local {
    pub fn key(&self) -> String {
        self.origin
            .as_ref()
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| format!("file:{}", self.path.display()))
    }
}

pub fn merge(snapshot: &Snapshot) -> Vec<Repo> {
    let mut repos = BTreeMap::new();
    for r in &snapshot.remotes {
        let (owner, name) = r.full.split_once('/').unwrap_or(("", &r.full));
        let key = r.full.to_ascii_lowercase();
        repos.insert(
            key.clone(),
            Repo {
                key,
                owner: owner.into(),
                name: name.into(),
                updated: r.pushed,
                remote: Some(r.clone()),
                ..Default::default()
            },
        );
    }
    for l in &snapshot.locals {
        let key = l.key();
        let repo = repos.entry(key.clone()).or_insert_with(|| Repo {
            key,
            name: l
                .origin
                .as_ref()
                .and_then(|o| o.split_once('/'))
                .map(|(_, n)| n.to_owned())
                .unwrap_or_else(|| {
                    l.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
            ..Default::default()
        });
        repo.updated = repo.updated.max(l.updated);
        repo.copies.push(l.clone());
    }
    for repo in repos.values_mut() {
        let mut names = HashSet::new();
        let mut search = repo.key.clone();
        if let Some(r) = &repo.remote {
            names.extend(r.heads.keys());
            for name in r.heads.keys() {
                search.push_str(" origin/");
                search.push_str(name);
            }
            search.push_str(&format!(" {}", r.language));
        }
        for l in &repo.copies {
            names.extend(l.heads.keys());
            names.extend(l.tracking.keys());
            for name in l.tracking.keys() {
                search.push_str(" origin/");
                search.push_str(name);
            }
            repo.attention |= l.modified.unwrap_or(0) > 0
                || l.heads
                    .iter()
                    .any(|(b, id)| repo.remote.as_ref().and_then(|r| r.heads.get(b)) != Some(id));
        }
        repo.branch_count = names.len();
        for n in names {
            search.push(' ');
            search.push_str(n);
        }
        repo.search = search.to_lowercase();
    }
    let mut out: Vec<_> = repos.into_values().collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.updated));
    out
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LineStats {
    #[default]
    Pending,
    Unavailable,
    Known {
        added: u64,
        removed: u64,
    },
}

#[derive(Debug, Default, Clone)]
pub struct Commit {
    pub lines: LineStats,
    pub id: String,
    pub parents: Vec<String>,
    pub title: String,
    pub author: String,
    pub at: i64,
}

#[derive(Debug, Clone)]
pub struct Link {
    pub title: String,
    pub info: String,
    pub url: String,
    pub failed: bool,
}

#[derive(Default, Debug, Clone)]
pub struct Checks {
    pub pulls: Vec<Link>,
    pub actions: Vec<Link>,
    pub errors: Vec<String>,
}
