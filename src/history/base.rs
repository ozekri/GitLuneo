//! A merge base is observable. The name of the branch originally forked is not.
use super::{Source, Tip};
use crate::worker::Session;
use git2::{Oid, Repository};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub struct Base {
    pub reference: String,
    pub oid: String,
    pub tied: bool,
    pub limited: bool,
}

pub struct Comparison {
    head: Tip,
    candidates: Vec<Tip>,
    aliases: HashSet<String>,
    limited: bool,
}

impl Comparison {
    pub fn new(head: &Tip, tips: &[Tip], default: &str) -> Option<Self> {
        let default = if default.is_empty() {
            if tips.iter().any(|t| t.name == "main") {
                "main"
            } else {
                "master"
            }
        } else {
            default
        };
        if head.name == default {
            return None;
        }
        let mut refs: Vec<_> = tips
            .iter()
            .filter(|t| t.name != head.name && t.source != Source::Past)
            .filter(|t| !head.online() || t.online())
            .collect();
        // Keep the default branch and the matching source on ties. A tracked
        // origin and its local counterpart must not compete twice at one SHA.
        refs.sort_by_key(|t| (t.name != default, t.source != head.source));
        let mut first = HashMap::new();
        let mut aliases = HashSet::new();
        refs.retain(|t| match first.insert(&t.oid, &t.name) {
            None => true,
            Some(name) => {
                if name != &t.name {
                    aliases.insert(t.oid.clone());
                }
                false
            }
        });
        if refs.is_empty() {
            return None;
        }
        let limit = if head.online() { 24 } else { 64 };
        Some(Self {
            head: head.clone(),
            aliases,
            limited: refs.len() > limit,
            candidates: refs.into_iter().take(limit).cloned().collect(),
        })
    }

    pub(crate) fn resolve(
        &self,
        git: Option<&Repository>,
        remote: Option<&str>,
        session: &Session,
        account: &str,
        active: &impl Fn() -> bool,
    ) -> Option<Base> {
        // Count commits exclusive to the selected branch. Timestamps, tip
        // order and the first visible parent are unreliable around merges.
        let head = Oid::from_str(&self.head.oid).ok()?;
        let mut distances = Vec::new();
        for tip in &self.candidates {
            if !active() {
                return None;
            }
            let other = Oid::from_str(&tip.oid).ok()?;
            let counts = if other == head {
                Some((0, 0))
            } else {
                git.and_then(|g| g.graph_ahead_behind(head, other).ok())
            };
            distances.push(counts);
        }
        let mut client = None;
        if self.head.online()
            && distances.contains(&None)
            && active()
            && let Some(repo) = remote
            && let Ok(api) = session.connect(account)
        {
            if let Ok(counts) = api.branch_distances(repo, &self.head, &self.candidates) {
                for (pair, live) in distances.iter_mut().zip(counts) {
                    if live.is_some() {
                        *pair = live;
                    }
                }
            }
            client = Some((api, repo));
        }
        let (index, tied) = closest(&distances)?;
        let other = &self.candidates[index];
        let (_, behind) = distances[index]?;
        if !active() {
            return None;
        }
        let oid = if behind == 0 {
            other.oid.clone()
        } else if let Some(base) =
            git.and_then(|g| g.merge_base(head, Oid::from_str(&other.oid).ok()?).ok())
        {
            base.to_string()
        } else {
            let (api, repo) = client?;
            api.common_commit(repo, &other.oid, &self.head.oid).ok()?
        };
        Some(Base {
            reference: other.label(),
            oid,
            tied: tied || self.aliases.contains(&other.oid),
            limited: self.limited || distances.contains(&None),
        })
    }
}

fn closest(distances: &[Option<(usize, usize)>]) -> Option<(usize, bool)> {
    // A descendant contains our entire branch and cannot be its parent.
    let mut viable = distances.iter().enumerate().filter_map(|(i, counts)| {
        let (ahead, behind) = (*counts)?;
        (ahead > 0 || behind == 0).then_some((i, ahead))
    });
    let best = viable.clone().min_by_key(|&(_, ahead)| ahead)?;
    Some((best.0, viable.any(|(i, n)| i != best.0 && n == best.1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_descendants_and_marks_ties_without_relying_on_dates() {
        assert_eq!(closest(&[Some((0, 2)), None]), None);
        assert_eq!(
            closest(&[Some((3, 1)), Some((2, 50)), Some((2, 0))]),
            Some((1, true))
        );
        assert_eq!(closest(&[None, Some((0, 0))]), Some((1, false)));
    }

    #[test]
    fn server_candidates_exclude_local_only_commits_and_aliases() {
        let tip = |name: &str, source, oid: &str| Tip {
            name: name.into(),
            source,
            oid: oid.into(),
        };
        let tips = vec![
            tip("feature", Source::GitHub, "f"),
            tip("feature", Source::Tracking, "t"),
            tip("main", Source::Pc, "private"),
            tip("other", Source::GitHub, "a"),
            tip("main", Source::GitHub, "a"),
            tip("feature", Source::Live, "old"),
            tip("local", Source::Pc, "only"),
        ];
        let req = Comparison::new(&tips[0], &tips, "main").unwrap();
        assert_eq!(req.candidates, vec![tips[4].clone()]);
        assert!(req.aliases.contains("a"));
        assert!(Comparison::new(&tips[4], &tips, "main").is_none());
    }
}
