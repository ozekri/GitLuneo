//! One set of rules for full GitHub syncs and single-repository refreshes.
use super::{Change, Remote, Snapshot, now};
use std::collections::{HashMap, HashSet};

const MAX_CHANGES: usize = 500;

/// Only the new prefix of the persisted activity list is eligible for alerts.
/// Pull requests never become persisted branch events.
#[derive(Default)]
pub struct RemoteDelta {
    pub added: usize,
    pub pulls: Vec<(String, u64)>,
}

#[derive(Default)]
struct Pending {
    changes: Vec<Change>,
    pulls: Vec<(String, u64)>,
}

impl Pending {
    fn compare(&mut self, at: i64, old: Option<&Remote>, repo: &Remote) {
        let mut push = |branch: &str, what: &str, tip: Option<&String>| {
            if self.changes.len() < MAX_CHANGES {
                self.changes.push(Change {
                    at,
                    full: repo.full.clone(),
                    branch: branch.to_owned(),
                    what: what.to_owned(),
                    tip: tip.cloned(),
                });
            }
        };
        let Some(old) = old else {
            push("", "repository_added", None);
            return;
        };
        for (name, oid) in &repo.heads {
            match old.heads.get(name) {
                None => push(name, "branch_created", Some(oid)),
                Some(before) if before != oid => push(name, "branch_updated", Some(oid)),
                _ => {}
            }
        }
        for (name, oid) in &old.heads {
            if !repo.heads.contains_key(name) {
                push(name, "branch_deleted", Some(oid));
            }
        }
        // An older cache has no PR baseline. Never replay existing PRs.
        if let (Some(before), Some(numbers)) = (&old.recent_pulls, &repo.recent_pulls) {
            let highest = before.iter().copied().max().unwrap_or(0);
            for &number in numbers.iter().rev().filter(|&&n| n > highest) {
                self.pulls.push((repo.full.clone(), number));
            }
        }
    }

    fn prepend(self, history: &mut Vec<Change>) -> RemoteDelta {
        let added = self.changes.len();
        if added != 0 {
            history.truncate(MAX_CHANGES - added);
            history.splice(..0, self.changes);
        }
        RemoteDelta {
            added,
            pulls: self.pulls,
        }
    }
}

impl Snapshot {
    pub fn replace_remote(&mut self, login: String, remotes: Vec<Remote>) -> RemoteDelta {
        let at = now();
        let mut pending = Pending::default();
        if self.login != login {
            self.changes.clear();
        } else if self.synced != 0 {
            let previous: HashMap<_, _> = self.remotes.iter().map(|r| (&r.full, r)).collect();
            for repo in &remotes {
                pending.compare(at, previous.get(&repo.full).copied(), repo);
            }
            let visible: HashSet<_> = remotes.iter().map(|r| r.full.as_str()).collect();
            self.changes.retain(|c| visible.contains(c.full.as_str()));
            self.changes.truncate(MAX_CHANGES);
        }
        self.login = login;
        self.synced = at;
        self.remotes = remotes;
        pending.prepend(&mut self.changes)
    }

    /// Ignore stale or identical replies. Only a full sync sets the account timestamp.
    pub fn refresh_remote(&mut self, next: Remote) -> Option<RemoteDelta> {
        let old = self.remotes.iter_mut().find(|r| r.full == next.full)?;
        if *old == next {
            return None;
        }
        let mut pending = Pending::default();
        if self.synced != 0 {
            pending.compare(now(), Some(old), &next);
        }
        *old = next;
        Some(pending.prepend(&mut self.changes))
    }
}
