//! A history is a union of reachable commits, not concatenated branch logs.
//! Keep immutable streams by tip SHA so filtering does not touch disk or GitHub.
pub mod base;
use crate::model::{Branch, Commit, LineStats};
use std::collections::{BinaryHeap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Pc,
    /// Server branch, also the local origin ref when both agree.
    GitHub,
    /// Real refs/remotes/origin/* from the last local fetch, read-only.
    Tracking,
    /// GitHub tip differs from the stored remote-tracking ref.
    Live,
    Past,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tip {
    pub name: String,
    pub oid: String,
    pub source: Source,
}
impl Tip {
    pub fn from_branches(branches: &[Branch]) -> Vec<Self> {
        let mut tips = Vec::new();
        let mut add = |name: &str, oid: &str, source| {
            tips.push(Self {
                name: name.to_string(),
                oid: oid.to_string(),
                source,
            })
        };
        for b in branches {
            if let Some(oid) = &b.local {
                add(&b.name, oid, Source::Pc);
            }
            if let Some(oid) = &b.tracking {
                add(&b.name, oid, Source::Tracking);
            }
            if let Some(oid) = &b.remote {
                add(&b.name, oid, Source::server(b.tracking.as_ref(), oid));
            }
        }
        tips
    }

    pub fn online(&self) -> bool {
        matches!(self.source, Source::GitHub | Source::Live | Source::Past)
    }
    /// Only UI labels are qualified. Git operations always get the raw name.
    pub fn label(&self) -> String {
        self.source.label(&self.name)
    }
}
impl Source {
    pub fn server(fetched: Option<&String>, remote: &str) -> Self {
        if fetched.is_some_and(|id| id != remote) {
            Self::Live
        } else {
            Self::GitHub
        }
    }
    pub fn label(self, name: &str) -> String {
        match self {
            Self::Pc => name.to_owned(),
            Self::GitHub | Self::Tracking | Self::Past => format!("origin/{name}"),
            Self::Live => format!("GitHub {name}"),
        }
    }
}
pub type Batch = Vec<(String, Vec<Commit>)>;

pub enum Piece {
    Base(base::Base),
    Local(Batch),
    GitHub(Vec<RemotePage>),
}

pub struct RemotePage {
    pub sha: String,
    pub after: Option<String>,
    pub next: Option<String>,
    pub commits: Vec<Commit>,
}

/// A rail holds disjoint child-to-parent intervals in display order. We keep
/// one entry per real Git edge, even if it runs past hundreds of other nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub child: usize,
    pub parent: usize,
    pub color: usize,
}
#[derive(Default, Debug)]
pub struct Row {
    pub id: String,
    pub column: usize,
    pub color: usize,
    pub labels: Vec<usize>,
    pub parents: Vec<usize>,
    pub children: Vec<usize>,
    pub truncated: bool,
    /// For up to 64 visible tips, store membership directly on the row.
    pub membership: u64,
}
impl Row {
    pub fn marker(&self) -> usize {
        self.labels.first().copied().unwrap_or(self.color)
    }
    pub fn landmark(&self) -> bool {
        !self.labels.is_empty()
            || self.parents.len() != 1
            || self.children.len() != 1
            || self.truncated
    }
}
#[derive(Default)]
pub struct History {
    pub base: Option<base::Base>,
    pub generation: u64,
    pub tips: Vec<Tip>,
    pub enabled: Vec<bool>,
    pub commits: HashMap<String, Commit>,
    streams: HashMap<String, Vec<String>>,
    pub rows: Vec<Row>,
    pub rails: Vec<Vec<Edge>>,
    pub landmarks: Vec<usize>,
    pub ref_order: Vec<usize>,
    pub merges: usize,
    pub forks: usize,
    pub heads: usize,
    pub incomplete: bool,
    pub more: HashSet<String>,
    pub cursors: HashMap<String, String>,
}
impl History {
    pub fn new(tips: Vec<Tip>) -> Self {
        Self {
            enabled: vec![true; tips.len()],
            tips,
            ..Default::default()
        }
    }
    pub fn receive(&mut self, piece: Piece, limit: usize) {
        match piece {
            Piece::Base(base) => self.base = Some(base),
            Piece::Local(batch) => self.insert(batch, limit),
            Piece::GitHub(pages) => {
                for RemotePage {
                    sha,
                    after,
                    next,
                    commits,
                } in pages
                {
                    if after.as_ref() != self.cursors.get(&sha) {
                        continue;
                    }
                    let stream = self.streams.entry(sha.clone()).or_default();
                    if after.is_none() {
                        stream.clear();
                    }
                    for c in commits {
                        stream.push(c.id.clone());
                        // A shared ancestor may already be in the local stream.
                        self.commits
                            .entry(c.id.clone())
                            .and_modify(|stored| {
                                if !matches!(stored.lines, LineStats::Known { .. })
                                    && matches!(c.lines, LineStats::Known { .. })
                                {
                                    stored.lines = c.lines;
                                }
                            })
                            .or_insert(c);
                    }
                    if let Some(cursor) = next {
                        self.more.insert(sha.clone());
                        self.cursors.insert(sha, cursor);
                    } else {
                        self.more.remove(&sha);
                        self.cursors.remove(&sha);
                    }
                }
                self.rebuild();
            }
        }
    }
    pub fn insert(&mut self, streams: Batch, limit: usize) {
        for (sha, mut commits) in streams {
            self.cursors.remove(&sha);
            if commits.len() > limit {
                self.more.insert(sha.clone());
                commits.truncate(limit);
            } else {
                self.more.remove(&sha);
            }
            let ids = commits.iter().map(|c| c.id.clone()).collect();
            for c in commits {
                self.commits.entry(c.id.clone()).or_insert(c);
            }
            self.streams.insert(sha, ids);
        }
        self.rebuild();
    }
    pub fn known_on_github(&self, oid: &str) -> bool {
        self.tips.iter().any(|t| {
            t.online()
                && self
                    .streams
                    .get(&t.oid)
                    .is_some_and(|s| s.iter().any(|id| id == oid))
        })
    }
    pub fn loaded(&self, oid: &str) -> bool {
        self.streams.contains_key(oid)
    }
    pub fn local_page_short(&self, oid: &str, depth: usize) -> bool {
        self.more.contains(oid)
            && !self.cursors.contains_key(oid)
            && self.streams.get(oid).is_some_and(|s| s.len() < depth)
    }
    pub fn select(&mut self, only: Option<usize>) {
        self.base = None;
        for (i, on) in self.enabled.iter_mut().enumerate() {
            *on = only.is_none_or(|k| k == i);
        }
        self.rebuild();
    }
    pub fn toggle(&mut self, i: usize) {
        if let Some(v) = self.enabled.get_mut(i) {
            *v = !*v;
            self.rebuild();
        }
    }
    pub fn active(&self) -> usize {
        self.enabled.iter().filter(|on| **on).count()
    }
    pub fn rebuild(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        let mut refs: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, t) in self
            .tips
            .iter()
            .enumerate()
            .filter(|(i, _)| self.enabled[*i])
        {
            refs.entry(&t.oid).or_default().push(i);
        }
        // An overlapping page on another branch can supply missing parents.
        // Follow actual edges from selected tips through the entire cache.
        // A shared ancestor stays visible even when its own alias is hidden.
        let mut pending = HashMap::<&str, usize>::new();
        let mut stack = Vec::new();
        for &id in refs.keys() {
            if let Some(c) = self.commits.get(id) {
                pending.insert(id, 0);
                stack.push(c);
            }
        }
        while let Some(c) = stack.pop() {
            for parent in &c.parents {
                if let Some(p) = self.commits.get(parent) {
                    let n = pending.entry(&p.id).or_insert_with(|| {
                        stack.push(p);
                        0
                    });
                    *n += 1;
                }
            }
        }
        // Only commits without pending children can be drawn, even when
        // author clocks disagree.
        let mut queue = BinaryHeap::new();
        for (&id, &n) in &pending {
            if n == 0 {
                queue.push((self.commits[id].at, id));
            }
        }
        let mut rows = Vec::with_capacity(pending.len());
        while let Some((_, id)) = queue.pop() {
            let c = &self.commits[id];
            let mut row = Row {
                id: id.into(),
                labels: refs.remove(id).unwrap_or_default(),
                ..Default::default()
            };
            for parent in &c.parents {
                if let Some(n) = pending.get_mut(parent.as_str()) {
                    *n -= 1;
                    if *n == 0 {
                        queue.push((self.commits[parent].at, parent));
                    }
                } else {
                    row.truncated = true;
                }
            }
            rows.push(row);
        }
        let index: HashMap<&str, usize> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| (self.commits[&r.id].id.as_str(), i))
            .collect();
        for i in 0..rows.len() {
            for id in &self.commits[&rows[i].id].parents {
                if let Some(&j) = index.get(id.as_str()) {
                    rows[i].parents.push(j);
                    rows[j].children.push(i);
                }
            }
        }
        self.merges = rows
            .iter()
            .filter(|r| self.commits[&r.id].parents.len() > 1)
            .count();
        self.forks = rows.iter().filter(|r| r.children.len() > 1).count();
        self.heads = rows.iter().filter(|r| r.children.is_empty()).count();
        self.incomplete = rows.iter().any(|r| r.truncated);
        self.rails = layout(&mut rows);
        // Accumulate visible descendants once, in topological order. Two
        // parents of a merge may both lead to the same base: use union, not
        // addition. Only known parent links contribute to membership.
        self.ref_order = rows.iter().flat_map(|r| r.labels.iter().copied()).collect();
        if self.ref_order.len() <= 64 {
            let mut bit = 0;
            for i in 0..rows.len() {
                for _ in 0..rows[i].labels.len() {
                    rows[i].membership |= 1u64 << bit;
                    bit += 1;
                }
                let bits = rows[i].membership;
                let (above, below) = rows.split_at_mut(i + 1);
                for &parent in &above[i].parents {
                    below[parent - i - 1].membership |= bits;
                }
            }
        }
        // Keep both ends of a bend. Every omitted stretch is then straight
        // through all its rails. No invented parent links in the condensed view.
        self.landmarks = rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                (r.landmark()
                    || r.parents.iter().any(|&p| rows[p].children.len() > 1)
                    || r.children.iter().any(|&c| rows[c].parents.len() > 1))
                .then_some(i)
            })
            .collect();
        self.rows = rows;
    }
    pub fn has_more(&self) -> bool {
        self.incomplete
            && self
                .tips
                .iter()
                .zip(&self.enabled)
                .any(|(t, &on)| on && self.more.contains(&t.oid))
    }
    pub fn linear(&self) -> bool {
        self.heads == 1 && self.merges == 0 && self.forks == 0
    }
    pub fn row_index(&self, oid: &str) -> Option<usize> {
        self.rows.iter().position(|r| r.id == oid)
    }
    /// Look up the edge intersecting the boundary below each displayed row.
    /// The caller can draw only the visible rows, even in a very long history.
    pub fn edges_after(&self, row: usize) -> impl Iterator<Item = (usize, Edge)> + '_ {
        self.rails
            .iter()
            .enumerate()
            .filter_map(move |(col, rail)| {
                let i = rail.partition_point(|edge| edge.parent <= row);
                let edge = *rail.get(i)?;
                (edge.child <= row).then_some((col, edge))
            })
    }
    pub fn containing_tips(&self, i: usize) -> Vec<usize> {
        let Some(row) = self.rows.get(i) else {
            return vec![];
        };
        if self.ref_order.len() <= 64 {
            return self
                .ref_order
                .iter()
                .enumerate()
                .filter_map(|(j, &index)| (row.membership & (1u64 << j) != 0).then_some(index))
                .collect();
        }
        // Avoid allocating an unbounded rows × branches matrix. For very
        // large branch sets compute exact membership on demand in the inspector.
        let mut found = Vec::new();
        let mut seen = vec![false; i + 1];
        seen[i] = true;
        for j in (0..=i).rev() {
            if seen[j] {
                found.extend_from_slice(&self.rows[j].labels);
                for &child in &self.rows[j].children {
                    seen[child] = true;
                }
            }
        }
        found.reverse();
        found
    }
    pub fn ancestry(&self, root: usize) -> Vec<bool> {
        let mut keep = vec![false; self.rows.len()];
        if root < keep.len() {
            keep[root] = true;
            for (i, row) in self.rows.iter().enumerate().skip(root) {
                if keep[i] {
                    for &p in &row.parents {
                        keep[p] = true;
                    }
                }
            }
        }
        keep
    }
}

/// A first parent continues on its child's rail. A merge opens additional
/// rails, and a fork closes them *at the shared commit*, never mid-edge.
/// Released slots can be reused without shifting any unrelated lines.
fn layout(rows: &mut [Row]) -> Vec<Vec<Edge>> {
    let mut rails: Vec<Vec<Edge>> = Vec::new();
    let mut serial = 0;
    for i in 0..rows.len() {
        let incoming = rails.iter().enumerate().find_map(|(col, rail)| {
            rail.last()
                .filter(|e| e.parent == i)
                .map(|e| (col, e.color))
        });
        let (col, color) = incoming.unwrap_or_else(|| {
            let col = vacant(&rails, i);
            let color = next_color(&rails, i, rows[i].labels.first().copied(), &mut serial);
            (col, color)
        });
        rows[i].column = col;
        rows[i].color = color;
        if col == rails.len() {
            rails.push(vec![]);
        }
        for (k, &p) in rows[i].parents.iter().enumerate() {
            let (lane, line) = if k == 0 {
                (col, color)
            } else {
                (
                    vacant(&rails, i),
                    next_color(&rails, i, rows[p].labels.first().copied(), &mut serial),
                )
            };
            if lane == rails.len() {
                rails.push(vec![]);
            }
            rails[lane].push(Edge {
                child: i,
                parent: p,
                color: line,
            });
        }
    }
    rails
}

fn vacant(rails: &[Vec<Edge>], i: usize) -> usize {
    rails
        .iter()
        .position(|r| r.last().is_none_or(|e| e.parent <= i))
        .unwrap_or(rails.len())
}

pub const PALETTE_SIZE: usize = 16;
fn next_color(
    rails: &[Vec<Edge>],
    i: usize,
    preferred: Option<usize>,
    serial: &mut usize,
) -> usize {
    let start = preferred.unwrap_or(*serial);
    let mut used = [false; PALETTE_SIZE];
    for rail in rails {
        if let Some(e) = rail.last().filter(|e| e.parent > i) {
            used[e.color % PALETTE_SIZE] = true;
        }
    }
    let choice = (start..start + PALETTE_SIZE)
        .find(|c| !used[c % PALETTE_SIZE])
        .unwrap_or(start);
    *serial = choice + 1;
    choice
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tip(name: &str, id: &str) -> Tip {
        Tip {
            name: name.into(),
            oid: id.into(),
            source: Source::Pc,
        }
    }
    fn commit(id: &str, p: &[&str], at: i64) -> Commit {
        Commit {
            id: id.into(),
            parents: p.iter().map(|s| s.to_string()).collect(),
            at,
            ..Default::default()
        }
    }
    #[test]
    fn shared_ancestor_keeps_counts_when_pages_arrive_in_either_order() {
        let local = commit("base", &[], 1);
        let mut remote = local.clone();
        remote.lines = LineStats::Known {
            added: 23,
            removed: 1,
        };
        for remote_first in [true, false] {
            let mut h = History::new(vec![tip("main", "base")]);
            let mut pages = [
                Piece::Local(vec![("base".into(), vec![local.clone()])]),
                Piece::GitHub(vec![RemotePage {
                    sha: "base".into(),
                    after: None,
                    next: None,
                    commits: vec![remote.clone()],
                }]),
            ];
            if remote_first {
                pages.reverse();
            }
            for page in pages {
                h.receive(page, 80);
            }
            assert_eq!(h.commits["base"].lines, remote.lines);
        }
    }

    #[test]
    fn union_is_topological_even_when_parent_is_newer() {
        let mut h = History::new(vec![
            tip("main", "a"),
            tip("feature", "b"),
            tip("alias", "a"),
        ]);
        let base = commit("base", &[], 50);
        h.insert(
            vec![
                ("a".into(), vec![commit("a", &["base"], 3), base.clone()]),
                ("b".into(), vec![commit("b", &["base"], 2), base]),
            ],
            80,
        );
        assert_eq!(h.rows.len(), 3);
        assert_eq!(h.rows[0].labels, vec![0, 2]);
        assert_eq!(h.rows[2].id, "base");
        h.toggle(1);
        assert_eq!(h.rows.len(), 2);
        assert!(h.rows.iter().all(|r| r.id != "b"));
        h.select(Some(1));
        assert_eq!(h.rows[0].id, "b");
        assert_eq!(h.active(), 1);
        h.toggle(1);
        assert!(h.rows.is_empty());
        h.select(None);
        assert_eq!(h.rows.len(), 3);
    }
    #[test]
    fn merge_forks_and_rejoins_without_repeating_the_parent() {
        let mut h = History::new(vec![tip("main", "merge"), tip("side", "right")]);
        h.insert(
            vec![(
                "merge".into(),
                vec![
                    commit("merge", &["left", "right"], 5),
                    commit("left", &["root"], 4),
                    commit("right", &["root"], 3),
                    commit("root", &[], 2),
                ],
            )],
            80,
        );
        assert_eq!(h.rows[0].parents, [1, 2]);
        assert_eq!(h.rows[2].column, 1);
        assert_eq!(h.rows[3].children, [1, 2]);
        assert_eq!(h.rails.len(), 2);
        assert_eq!(h.edges_after(2).count(), 2);
        assert_eq!(h.merges, 1);
        assert_eq!(h.forks, 1);
        assert!(!h.linear());
        assert_eq!(h.rows[2].labels, vec![1]);
        assert_eq!(h.containing_tips(0), [0]);
        assert_eq!(h.containing_tips(1), [0]);
        assert_eq!(h.containing_tips(2), [0, 1]);
        assert_eq!(h.containing_tips(3), [0, 1]);
        h.toggle(1);
        assert_eq!(h.containing_tips(3), [0]);
    }
    #[test]
    fn landmarks_collapse_linear_stretches_without_losing_commits() {
        let mut h = History::new(vec![tip("main", "899")]);
        let commits = (0..900)
            .rev()
            .map(|n| {
                let mut c = commit(&n.to_string(), &[], n);
                if n > 0 {
                    c.parents.push((n - 1).to_string());
                }
                c
            })
            .collect();
        h.insert(vec![("899".into(), commits)], 1000);
        assert_eq!(h.landmarks, vec![0, 899]);
        assert_eq!(h.rails.len(), 1);
        assert!(h.linear());
        assert_eq!(h.edges_after(443).next().unwrap().1.parent, 444);
        assert_eq!(h.row_index("4"), Some(895));
        assert_eq!(h.ancestry(893).iter().filter(|v| **v).count(), 7);
    }
    #[test]
    fn columns_remain_connected_through_octopus_merge_and_tagged_parent() {
        let mut h = History::new(vec![
            tip("main", "m"),
            tip("a", "left"),
            tip("b", "right"),
            tip("c", "middle"),
        ]);
        h.insert(
            vec![(
                "m".into(),
                vec![
                    commit("m", &["left", "middle", "right"], 8),
                    commit("right", &["root"], 7),
                    commit("left", &["root"], 6),
                    commit("middle", &["root"], 5),
                    commit("root", &[], 2),
                ],
            )],
            80,
        );
        assert_eq!(h.rows.len(), 5);
        assert_eq!(h.rows[0].parents, [2, 3, 1]);
        assert_eq!(h.rails.len(), 3);
        assert_eq!(h.edges_after(3).count(), 3);
        assert_eq!(h.rows[4].children.len(), 3);
        assert_exact_edges(&h);
        assert_eq!(h.rows.last().unwrap().id, "root");
    }
    #[test]
    fn github_pages_resume_once_without_losing_the_first_page() {
        let mut h = History::new(vec![tip("main", "x")]);
        h.receive(
            Piece::GitHub(vec![RemotePage {
                sha: "x".into(),
                after: None,
                next: Some("cursor".into()),
                commits: vec![commit("x", &["y"], 1)],
            }]),
            1,
        );
        assert!(h.more.contains("x"));
        for resume in ["stale", "cursor", "cursor"] {
            h.receive(
                Piece::GitHub(vec![RemotePage {
                    sha: "x".into(),
                    after: Some(resume.into()),
                    next: None,
                    commits: vec![commit("y", &[], 0)],
                }]),
                1,
            );
        }
        assert_eq!(h.rows.len(), 2);
        assert_eq!(h.streams["x"], vec!["x", "y"]);
        assert!(h.cursors.is_empty() && h.more.is_empty());
    }
    #[test]
    fn more_only_marks_exact_truncation() {
        let mut h = History::new(vec![tip("main", "a")]);
        h.insert(
            vec![(
                "a".into(),
                vec![commit("a", &["b"], 2), commit("b", &[], 1)],
            )],
            1,
        );
        assert!(h.rows[0].truncated && h.more.contains("a"));
    }

    #[test]
    fn overlapping_pages_complete_history_even_after_hiding_the_older_tip() {
        let mut h = History::new(vec![tip("main", "a"), tip("older", "b")]);
        h.insert(
            vec![(
                "a".into(),
                vec![commit("a", &["b"], 3), commit("b", &["c"], 2)],
            )],
            1,
        );
        assert!(h.has_more());
        h.insert(
            vec![(
                "b".into(),
                vec![commit("b", &["c"], 2), commit("c", &[], 1)],
            )],
            2,
        );
        assert_eq!(h.rows.len(), 3);
        assert!(!h.has_more());
        h.select(Some(0));
        assert_eq!(h.rows.len(), 3);
        assert!(h.rows[1].labels.is_empty());
        assert_eq!(h.containing_tips(2), [0]);
        assert!(!h.has_more());
        h.select(Some(1));
        assert_eq!(h.rows.len(), 2);
        assert_eq!(h.rows[0].id, "b");
    }

    fn assert_exact_edges(h: &History) {
        let mut expected = Vec::new();
        for (i, r) in h.rows.iter().enumerate() {
            for p in &h.commits[&r.id].parents {
                if let Some(j) = h.row_index(p) {
                    assert!(j > i);
                    expected.push((i, j));
                }
            }
        }
        let mut actual = Vec::new();
        for (col, rail) in h.rails.iter().enumerate() {
            assert!(rail.windows(2).all(|p| p[0].parent <= p[1].child));
            for e in rail {
                actual.push((e.child, e.parent));
                for i in e.child..e.parent {
                    assert!(h.edges_after(i).any(|(c, edge)| c == col && edge == *e));
                    if e.child != i {
                        assert_ne!(h.rows[i].column, col, "edge runs over another commit");
                    }
                }
            }
        }
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(actual, expected);
    }
    #[test]
    fn unrelated_tips_leave_their_own_rails_at_the_exact_base() {
        let mut h = History::new(vec![tip("feature", "f"), tip("main", "m"), tip("tag", "s")]);
        let common = commit("base", &[], 0);
        h.insert(
            vec![
                (
                    "m".into(),
                    vec![
                        commit("m", &["s"], 7),
                        commit("s", &["r"], 5),
                        commit("r", &["base"], 3),
                        common.clone(),
                    ],
                ),
                ("f".into(), vec![commit("f", &["base"], 6), common]),
            ],
            80,
        );
        assert_eq!(
            h.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["m", "f", "s", "r", "base"]
        );
        assert_eq!(h.rails.len(), 2);
        assert_eq!(h.rows[0].color, h.rows[2].color);
        assert_eq!(
            h.rails[1],
            [Edge {
                child: 1,
                parent: 4,
                color: h.rows[1].color
            }]
        );
        assert_eq!(h.ancestry(1), [false, true, false, false, true]);
        assert_exact_edges(&h);
        h.toggle(0);
        assert!(h.linear());
        assert_eq!(h.rails.len(), 1);
        assert_eq!(h.rows[1].labels, [2]);
        assert_exact_edges(&h);
    }

    #[test]
    fn membership_handles_more_than_a_machine_word_and_aliases() {
        let mut h = History::new((0..80).map(|i| tip(&format!("t{i}"), "head")).collect());
        h.insert(
            vec![(
                "head".into(),
                vec![commit("head", &["root"], 1), commit("root", &[], 0)],
            )],
            80,
        );
        let mut actual = h.containing_tips(1);
        actual.sort_unstable();
        assert_eq!(actual, (0..80).collect::<Vec<_>>());
        for i in 0..16 {
            h.toggle(i);
        }
        assert_eq!(h.containing_tips(1), (16..80).collect::<Vec<_>>());
        assert_eq!(h.rows[1].membership, u64::MAX);
    }
}
