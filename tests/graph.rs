//! Cross-check topology using real Git objects, independent of the UI renderer.
use git2::{Oid, Repository, Signature, Time};
use gitluneo::{
    history::{History, Piece, RemotePage, Source, Tip},
    loader::Load,
    model::Commit,
    worker::{Event, Workers},
};
use std::collections::BTreeSet;

fn node(repo: &Repository, label: &str, time: i64, parents: &[Oid]) -> Oid {
    let stamp = Signature::new("Example", "test@example.org", &Time::new(time, 0)).unwrap();
    let tree = repo
        .find_tree(repo.index().unwrap().write_tree().unwrap())
        .unwrap();
    let parents = parents
        .iter()
        .map(|&id| repo.find_commit(id).unwrap())
        .collect::<Vec<_>>();
    repo.commit(
        None,
        &stamp,
        &stamp,
        label,
        &tree,
        &parents.iter().collect::<Vec<_>>(),
    )
    .unwrap()
}
fn tip(name: &str, oid: String) -> Tip {
    Tip {
        name: name.into(),
        oid,
        source: Source::Pc,
    }
}

#[test]
fn graph_matches_git_ancestry_and_exact_parent_links_under_every_filter() {
    let root = tempfile::tempdir().unwrap();
    let repo = Repository::init(root.path()).unwrap();
    // Two merges with overlapping ancestry and a live, unmerged branch.
    // The skewed clock on "base" must not put it before its children.
    let base = node(&repo, "base", 30, &[]);
    let common = node(&repo, "common", 2, &[base]);
    let a = node(&repo, "a", 4, &[common]);
    let b = node(&repo, "b", 8, &[common]);
    let topic = node(&repo, "topic", 11, &[b]);
    let c = node(&repo, "c", 7, &[common]);
    let m = node(&repo, "merge a and b", 9, &[a, b]);
    let head = node(&repo, "merge c", 10, &[m, c]);
    let mut h = History::new(vec![
        tip("main", head.to_string()),
        tip("topic", topic.to_string()),
        tip("release", m.to_string()),
        tip("same-as-main", head.to_string()),
    ]);
    // Exercise the same shared libgit2 reader as the graph, including an
    // abbreviated walk that stops before each branch has been exhausted.
    let mut work = Workers::start(&egui::Context::default());
    for limit in [2, 100] {
        let load = Load {
            comparison: None,
            path: Some(root.path().to_owned()),
            repo: None,
            tips: h.tips.clone(),
            cursors: Default::default(),
            limit,
            account: String::new(),
            offline: true,
        };
        let ticket = work.loader.fetch(load, work.port.clone());
        loop {
            match work
                .rx
                .recv_timeout(std::time::Duration::from_secs(8))
                .unwrap()
            {
                Event::HistoryPart(id, piece) if id == ticket => h.receive(piece, limit),
                Event::HistoryDone(id, err) if id == ticket => {
                    assert!(err.is_none(), "{err:?}");
                    break;
                }
                _ => {}
            }
        }
        assert!(h.tips.iter().all(|t| h.loaded(&t.oid)));
        assert_eq!(h.more.is_empty(), limit == 100);
    }
    assert_eq!(h.rows.len(), 8);
    assert_eq!(h.merges, 2);
    assert_eq!(h.forks, 2);
    for mask in 0..16 {
        for (i, on) in h.enabled.iter_mut().enumerate() {
            *on = (mask & (1 << i)) != 0;
        }
        h.rebuild();
        let mut expected_edges = BTreeSet::new();
        let mut rendered_edges = BTreeSet::new();
        for (i, row) in h.rows.iter().enumerate() {
            let id = Oid::from_str(&row.id).unwrap();
            let expected = h
                .tips
                .iter()
                .enumerate()
                .filter_map(|(j, t)| {
                    let target = Oid::from_str(&t.oid).unwrap();
                    (h.enabled[j]
                        && (id == target || repo.graph_descendant_of(target, id).unwrap()))
                    .then_some(j)
                })
                .collect::<BTreeSet<_>>();
            assert!(!expected.is_empty());
            assert_eq!(
                h.containing_tips(i).into_iter().collect::<BTreeSet<_>>(),
                expected
            );
            if row.landmark() {
                assert!(h.landmarks.contains(&i));
            }
            for p in repo.find_commit(id).unwrap().parent_ids() {
                let j = h.row_index(&p.to_string()).unwrap();
                assert!(i < j);
                expected_edges.insert((i, j));
            }
        }
        for (col, rail) in h.rails.iter().enumerate() {
            for edge in rail {
                assert!(rendered_edges.insert((edge.child, edge.parent)));
                for i in edge.child..edge.parent {
                    assert!(h.edges_after(i).any(|(lane, e)| col == lane && e == *edge));
                    if edge.child != i {
                        assert_ne!(h.rows[i].column, col);
                    }
                }
            }
        }
        assert_eq!(rendered_edges, expected_edges);
        for (j, t) in h.tips.iter().enumerate().filter(|(j, _)| h.enabled[*j]) {
            let root = h.row_index(&t.oid).unwrap();
            for (i, seen) in h.ancestry(root).into_iter().enumerate() {
                assert_eq!(seen, h.containing_tips(i).contains(&j));
            }
        }
    }
}

fn commit(id: &str, parent: &str, at: i64) -> Commit {
    Commit {
        id: id.to_string(),
        at,
        parents: if parent.is_empty() {
            vec![]
        } else {
            vec![parent.to_string()]
        },
        ..Default::default()
    }
}
#[test]
fn remote_pagination_waits_for_a_real_junction_then_joins_the_two_rails() {
    let mut a = tip("a", "left".into());
    let mut b = tip("b", "right".into());
    a.source = Source::GitHub;
    b.source = Source::GitHub;
    let mut h = History::new(vec![a, b]);
    let first = |sha: &str, parent: &str, at| RemotePage {
        sha: sha.to_string(),
        after: None,
        next: Some(format!("page-{sha}")),
        commits: vec![commit(sha, parent, at)],
    };
    h.receive(
        Piece::GitHub(vec![first("left", "one", 4), first("right", "two", 3)]),
        1,
    );
    assert_eq!(h.forks, 0);
    assert!(!h.linear());
    assert_eq!(h.edges_after(0).count(), 0);
    assert!(h.rows.iter().all(|r| r.truncated));
    for (sha, id) in [("right", "two"), ("left", "one")] {
        h.receive(
            Piece::GitHub(vec![RemotePage {
                sha: sha.into(),
                after: Some(format!("page-{sha}")),
                next: None,
                commits: vec![commit(id, "base", 2), commit("base", "", 1)],
            }]),
            2,
        );
    }
    assert_eq!(h.forks, 1);
    assert_eq!(h.rows.len(), 5);
    assert_eq!(h.rows.last().unwrap().id, "base");
    assert_eq!(h.containing_tips(4), vec![0, 1]);
    assert!(h.more.is_empty() && h.cursors.is_empty());
    assert_eq!(h.edges_after(3).count(), 2);
    h.select(Some(1));
    assert_eq!(h.rows.len(), 3);
    assert!(h.linear());
}

#[test]
fn explicit_origin_uses_real_tracking_refs_and_keeps_stale_sha_off_the_network() {
    use gitluneo::model::{Remote, Repo};
    let root = tempfile::tempdir().unwrap();
    let repo = Repository::init(root.path()).unwrap();
    let first = node(&repo, "fetched", 1, &[]);
    let second = node(&repo, "on disk", 2, &[first]);
    repo.reference("refs/heads/main", second, true, "local")
        .unwrap();
    repo.reference("refs/remotes/origin/main", first, true, "cached")
        .unwrap();
    repo.reference("refs/remotes/origin/topic/nested", first, true, "nested")
        .unwrap();
    repo.reference_symbolic(
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
        true,
        "default",
    )
    .unwrap();
    let l = gitluneo::local::inspect(root.path()).unwrap();
    assert_eq!(l.tracking.len(), 2);
    assert_eq!(l.tracking["topic/nested"], first.to_string());
    let mut r = Repo {
        copies: vec![l],
        ..Default::default()
    };
    let tips = Tip::from_branches(&r.branches(0));
    assert_eq!(
        tips.iter().map(Tip::label).collect::<Vec<_>>(),
        ["main", "origin/main", "origin/topic/nested"]
    );
    assert_eq!(r.reference_count(0), tips.len());
    assert!(!tips.iter().any(Tip::online));
    assert!(r.branches(0).iter().all(|b| b.remote.is_none()));
    let live = node(&repo, "server", 3, &[first]);
    r.remote = Some(Remote {
        heads: [("main".to_owned(), live.to_string())].into(),
        ..Default::default()
    });
    let tips = Tip::from_branches(&r.branches(0));
    assert_eq!(tips[0].label(), "main");
    assert_eq!(tips[1].label(), "origin/main");
    assert_eq!(tips[1].oid, first.to_string());
    assert!(!tips[1].online());
    assert_eq!(tips[2].label(), "GitHub main");
    assert_eq!(tips[2].oid, live.to_string());
    assert!(tips[2].online());
    assert_eq!(tips[2].name, "main");
    assert_eq!(r.reference_count(0), tips.len());
    r.remote
        .as_mut()
        .unwrap()
        .heads
        .insert("main".into(), first.to_string());
    let synced = Tip::from_branches(&r.branches(0));
    assert_eq!(synced.len(), 3);
    assert_eq!(r.reference_count(0), synced.len());
    assert_eq!(synced[1].source, Source::GitHub);
    let many = vec![synced[1].clone(); 200];
    assert_eq!(gitluneo::loader::local_depth(&many), 512);
    assert_eq!(
        repo.find_reference("refs/remotes/origin/main")
            .unwrap()
            .target(),
        Some(first)
    );
}

#[test]
fn branch_base_tracks_a_moving_parent_beyond_the_first_page() {
    use gitluneo::history::base::Comparison;
    let root = tempfile::tempdir().unwrap();
    let repo = Repository::init(root.path()).unwrap();
    let start = node(&repo, "start", 1, &[]);
    let split = node(&repo, "common on feature", 2, &[start]);
    let main = node(&repo, "main advanced", 80, &[start]);
    let parent = node(&repo, "feature advanced", 90, &[split]);
    let a = node(&repo, "first topic change", 4, &[split]);
    let b = node(&repo, "second topic change", 5, &[a]);
    let child = node(&repo, "child of topic", 6, &[b]);
    let selected = tip("topic", b.to_string());
    let mut tips = vec![
        selected.clone(),
        tip("main", main.to_string()),
        tip("feature", parent.to_string()),
        tip("child", child.to_string()),
    ];
    tips.push(Tip {
        name: "topic".into(),
        oid: a.to_string(),
        source: Source::Tracking,
    });
    let mut h = History::new(tips);
    h.select(Some(0));
    let mut work = Workers::start(&egui::Context::default());
    for (limit, first) in [(1, true), (10, false)] {
        let job = Load {
            path: Some(root.path().to_owned()),
            repo: None,
            tips: vec![selected.clone()],
            comparison: if first {
                Comparison::new(&selected, &h.tips, "main")
            } else {
                None
            },
            offline: true,
            limit,
            account: String::new(),
            cursors: Default::default(),
        };
        let ticket = work.loader.fetch(job, work.port.clone());
        loop {
            match work
                .rx
                .recv_timeout(std::time::Duration::from_secs(8))
                .unwrap()
            {
                Event::HistoryPart(id, piece) if id == ticket => h.receive(piece, limit),
                Event::HistoryDone(id, err) if id == ticket => {
                    assert_eq!(err, None);
                    break;
                }
                _ => {}
            }
        }
        let base = h.base.as_ref().unwrap();
        assert_eq!(base.reference, "feature");
        assert_eq!(base.oid, split.to_string());
        assert!(!base.tied);
        assert_eq!(h.row_index(&base.oid).is_none(), first);
        assert_eq!(h.active(), 1);
    }
    assert_eq!(h.rows.len(), 4);
    h.select(Some(1));
    assert!(h.base.is_none());
}
