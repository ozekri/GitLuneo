use git2::{Oid, Repository, Signature};
use gitluneo::{local::*, model::*};
use std::path::PathBuf;
use tempfile::tempdir;
#[test]
fn normalize_remotes_without_leaking_credentials() {
    for url in [
        "https://github.com/Test/Tool.git",
        "git@github.com:Test/Tool.git",
        "ssh://git@github.com:22/Test/Tool.git",
        "https://user:secret@github.com/Test/Tool/",
    ] {
        assert_eq!(github_origin(url).as_deref(), Some("Test/Tool"));
    }
    for url in [
        "https://example.com/Test/Tool",
        "file:///test",
        "github.com.evil:owner/repo",
        "https://github.com/owner/repo/tree/a",
        "https://github.com/../repo",
        "https://github.com/org/a?token=123",
    ] {
        assert!(github_origin(url).is_none());
    }
}
fn local_at(path: &str, origin: Option<&str>) -> Local {
    Local {
        path: PathBuf::from(path),
        origin: origin.map(String::from),
        heads: [("dev".into(), "123".into()), ("local".into(), "abc".into())].into(),
        ..Default::default()
    }
}
fn remote() -> Remote {
    Remote {
        full: "Org/Project".into(),
        heads: [
            ("dev".into(), "123".into()),
            ("remote".into(), "xyz".into()),
        ]
        .into(),
        ..Default::default()
    }
}
#[test]
fn deduplicate_without_conflating_repositories_or_copies() {
    let s = Snapshot {
        locals: vec![
            local_at("a/Project", Some("org/project")),
            local_at("b/Project", Some("Org/Project")),
            local_at("c/Project", None),
        ],
        remotes: vec![remote()],
        ..Default::default()
    };
    let repos = merge(&s);
    assert_eq!(repos.len(), 2);
    let joined = repos.iter().find(|r| r.remote.is_some()).unwrap();
    assert_eq!(joined.copies.len(), 2);
    assert_eq!(joined.branch_count, 3);
    let rows = joined.branches(0);
    for (name, state) in [
        ("dev", State::Equal),
        ("remote", State::Cloud),
        ("local", State::Local),
    ] {
        assert_eq!(rows.iter().find(|b| b.name == name).unwrap().state, state);
    }
    assert!(joined.attention);
}
#[test]
fn unavailable_remote_does_not_mean_unpublished() {
    let s = Snapshot {
        locals: vec![local_at("a/Project", Some("org/project"))],
        ..Default::default()
    };
    assert!(
        merge(&s)[0]
            .branches(0)
            .iter()
            .all(|b| b.state == State::Unconfirmed)
    );
}
#[test]
fn record_ref_changes_only_after_initial_load() {
    let mut snap = Snapshot::default();
    snap.replace_remote("demo".into(), vec![remote()]);
    assert!(snap.changes.is_empty());
    let mut next = remote();
    next.heads.remove("remote");
    next.heads.insert("dev".into(), "888".into());
    next.heads.insert("new".into(), "111".into());
    snap.replace_remote("demo".into(), vec![next.clone()]);
    assert_eq!(snap.changes.len(), 3);
    snap.replace_remote("demo".into(), vec![next]);
    assert_eq!(snap.changes.len(), 3);
    snap.replace_remote("other".into(), vec![]);
    assert!(snap.changes.is_empty());
}
#[test]
fn lines_count_root_changes_first_parent_merges_renames_and_binary_files() {
    let dir = tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    let sig = Signature::now("Demo", "demo@example.org").unwrap();
    let node = |name: &str, data: &[u8], parents: &[Oid]| {
        let mut builder = repo.treebuilder(None).unwrap();
        builder
            .insert(name, repo.blob(data).unwrap(), 0o100644)
            .unwrap();
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let prev: Vec<_> = parents
            .iter()
            .map(|&id| repo.find_commit(id).unwrap())
            .collect();
        repo.commit(
            None,
            &sig,
            &sig,
            "Sample",
            &tree,
            &prev.iter().collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let check = |id: Oid, added, removed| {
        assert_eq!(
            line_stats(&repo, &id.to_string()).unwrap(),
            LineStats::Known { added, removed }
        );
    };
    let root = node("a", b"first\nsecond\n", &[]);
    let left = node("a", b"first\n", &[root]);
    let right = node("a", b"first\nnew\nlast\n", &[root]);
    check(root, 2, 0);
    check(left, 0, 1);
    check(right, 2, 1);
    let merge = node("a", b"first\nnew\nlast\n", &[left, right]);
    check(merge, 2, 0);
    let renamed = node("b", b"first\nnew\nlast\n", &[merge]);
    check(renamed, 0, 0);
    check(node("b", b"first\nnew\nlast\n", &[renamed]), 0, 0);
    check(node("sound", b"\0\xff\n", &[]), 0, 0);
    assert!(line_stats(&repo, &Oid::zero().to_string()).is_err());
}

#[test]
fn missing_parent_is_not_counted_as_a_root() {
    let dir = tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    let tree = repo.treebuilder(None).unwrap().write().unwrap();
    let raw = format!(
        "tree {tree}\nparent {}\nauthor Demo <demo@example.org> 100 +0000\ncommitter Demo <demo@example.org> 100 +0000\n\nTruncated\n",
        "a".repeat(40)
    );
    let id = repo
        .odb()
        .unwrap()
        .write(git2::ObjectType::Commit, raw.as_bytes())
        .unwrap();
    assert_eq!(repo.find_commit(id).unwrap().tree_id(), tree);
    assert!(line_stats(&repo, &id.to_string()).is_err());
}

fn commit(repo: &Repository, parent: Option<Oid>) -> Oid {
    let author = Signature::now("Demo", "demo@example.org").unwrap();
    let tree = repo
        .find_tree(repo.index().unwrap().write_tree().unwrap())
        .unwrap();
    let prev = parent.map(|p| repo.find_commit(p).unwrap());
    repo.commit(
        Some("HEAD"),
        &author,
        &author,
        "Example",
        &tree,
        &prev.iter().collect::<Vec<_>>(),
    )
    .unwrap()
}
#[test]
fn real_repo_branch_creation_is_non_destructive_and_history_is_local() {
    let root = tempdir().unwrap();
    let path = root.path().join("project");
    let repo = Repository::init(&path).unwrap();
    let base = commit(&repo, None);
    let head = commit(&repo, Some(base));
    std::fs::write(path.join("note.txt"), "keep me").unwrap();
    let before = inspect(&path).unwrap();
    assert_eq!(before.modified, Some(1));
    create_branch(&path, "feature/topic", &base.to_string()).unwrap();
    assert!(create_branch(&path, "feature/topic", &head.to_string()).is_err());
    assert!(create_branch(&path, "bad name", &head.to_string()).is_err());
    let after = inspect(&path).unwrap();
    assert_eq!(before.branch, after.branch);
    assert_eq!(after.heads["feature/topic"], base.to_string());
    assert_eq!(
        std::fs::read_to_string(path.join("note.txt")).unwrap(),
        "keep me"
    );
    assert_eq!(history(&path, &head.to_string()).unwrap().len(), 2);
    let delta = compare(
        &path,
        &[("topic".into(), head.to_string(), base.to_string())],
    )
    .unwrap();
    assert_eq!(delta["topic"], State::Delta(1, 0));
    Repository::init(root.path().join("node_modules/ignored")).unwrap();
    assert_eq!(
        discover(&[root.path().to_path_buf(), path.clone()]).0,
        vec![path]
    );
}
#[test]
fn detects_a_new_local_branch_without_a_manual_rescan() {
    use gitluneo::worker::{Event, Task, Workers};
    use std::time::{Duration, Instant};
    let root = tempdir().unwrap();
    let repo = Repository::init(root.path()).unwrap();
    let base = commit(&repo, None);
    let worker = Workers::start(&egui::Context::default());
    worker
        .disk
        .send(Task::Scan(vec![root.path().to_owned()]))
        .unwrap();
    assert!(matches!(
        worker.rx.recv_timeout(Duration::from_secs(8)),
        Ok(Event::Scan(_, _, 0, 0))
    ));
    let start = Instant::now();
    create_branch(root.path(), "feature/live", &base.to_string()).unwrap();
    loop {
        let event = worker
            .rx
            .recv_timeout(Duration::from_secs(8).saturating_sub(start.elapsed()))
            .expect("missed local change");
        if let Event::Update(local) = event
            && local.heads.contains_key("feature/live")
        {
            break;
        }
    }
    println!("Local change detected in {:?}", start.elapsed());
}

#[test]
fn notices_origin_changes_and_skips_temporary_git_writes() {
    use gitluneo::worker::{Event, Task, Workers};
    use std::time::{Duration, Instant};
    let root = tempdir().unwrap();
    let repo = Repository::init(root.path()).unwrap();
    let base = commit(&repo, None);
    let worker = Workers::start(&egui::Context::default());
    worker
        .disk
        .send(Task::Scan(vec![root.path().to_owned()]))
        .unwrap();
    assert!(matches!(
        worker.rx.recv_timeout(Duration::from_secs(8)),
        Ok(Event::Scan(_, _, 0, 0))
    ));
    // An index lock alone is transient. A later rename to "index" still
    // causes a refresh. FETCH_HEAD alone is not a remote-tracking ref.
    for n in 0..10 {
        std::fs::write(repo.path().join("FETCH_HEAD"), format!("{n}")).unwrap();
        std::fs::write(repo.path().join("index.lock"), b"transient").unwrap();
        std::fs::remove_file(repo.path().join("index.lock")).unwrap();
    }
    assert!(matches!(
        worker.rx.recv_timeout(Duration::from_millis(850)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    let name = "topic/target";
    let start = Instant::now();
    repo.reference(&format!("refs/remotes/origin/{name}"), base, true, "fetch")
        .unwrap();
    loop {
        let event = worker
            .rx
            .recv_timeout(Duration::from_secs(8).saturating_sub(start.elapsed()))
            .expect("missed origin change");
        if let Event::Update(local) = event
            && local.tracking.contains_key(name)
        {
            assert_eq!(local.tracking[name], base.to_string());
            assert!(!local.heads.contains_key(name));
            break;
        }
    }
    println!("Origin change detected in {:?}", start.elapsed());
}

#[test]
fn tray_skips_worktree_noise_detects_commits_and_restores_status() {
    use gitluneo::worker::{Event, Task, Workers};
    use std::time::{Duration, Instant};
    let root = tempdir().unwrap();
    let repo = Repository::init(root.path()).unwrap();
    let base = commit(&repo, None);
    let worker = Workers::start(&egui::Context::default());
    let timeout = Duration::from_secs(8);
    worker
        .disk
        .send(Task::Scan(vec![root.path().to_owned()]))
        .unwrap();
    assert!(matches!(
        worker.rx.recv_timeout(timeout),
        Ok(Event::Scan(_, _, 0, 0))
    ));
    worker.disk.send(Task::Background(true)).unwrap();
    assert!(matches!(
        worker.rx.recv_timeout(timeout),
        Ok(Event::Refs(Local { modified: None, .. }))
    ));
    for i in 0..50 {
        std::fs::write(root.path().join("editing.txt"), format!("edit {i}")).unwrap();
        std::fs::write(repo.path().join("index.lock"), b"temporary").unwrap();
        std::fs::remove_file(repo.path().join("index.lock")).unwrap();
    }
    assert!(matches!(
        worker.rx.recv_timeout(Duration::from_millis(800)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    let start = Instant::now();
    let head = commit(&repo, Some(base)).to_string();
    loop {
        let msg = worker
            .rx
            .recv_timeout(timeout.saturating_sub(start.elapsed()))
            .expect("missed quiet commit");
        if let Event::Refs(local) = msg
            && local.heads.get(&local.branch) == Some(&head)
        {
            assert!(local.modified.is_none());
            break;
        }
    }
    worker
        .disk
        .send(Task::Preview(vec![(44, root.path().to_owned(), head)]))
        .unwrap();
    loop {
        if let Event::Previews(stats) = worker
            .rx
            .recv_timeout(timeout.saturating_sub(start.elapsed()))
            .unwrap()
        {
            assert_eq!(
                stats,
                [(
                    44,
                    LineStats::Known {
                        added: 0,
                        removed: 0
                    }
                )]
            );
            break;
        }
    }
    worker.disk.send(Task::Background(false)).unwrap();
    loop {
        if let Event::Update(local) = worker
            .rx
            .recv_timeout(timeout.saturating_sub(start.elapsed()))
            .unwrap()
        {
            assert_eq!(local.modified, Some(1));
            break;
        }
    }
}
