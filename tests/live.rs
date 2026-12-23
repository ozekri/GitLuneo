//! Opt-in smoke tests. These never write to the real checkout or GitHub.
use gitluneo::{github::Api, local};
use std::time::Instant;

#[test]
#[ignore = "requires both editors to be installed, never starts them"]
fn installed_editors() {
    use gitluneo::editor::Editor;
    for editor in [Editor::Cursor, Editor::Code] {
        let exe = editor
            .find()
            .unwrap_or_else(|| panic!("{} not installed", editor.label()));
        assert!(exe.is_absolute() && exe.is_file());
        assert_eq!(exe.extension().unwrap(), "exe");
    }
}

#[test]
#[ignore = "reads GitHub through the locally authenticated account"]
fn compare_remote_and_focus() {
    let timer = Instant::now();
    let api = Api::new(&gitluneo::github::accounts().unwrap()[0]).unwrap();
    let auth = timer.elapsed();
    let (_, repos) = api.index().unwrap();
    let index = timer.elapsed() - auth;
    let repo = repos
        .iter()
        .find(|r| r.full.ends_with("/GitLuneo"))
        .or_else(|| repos.first())
        .expect("no available repository");
    let result = api.focused(&repo.full).unwrap();
    assert!(
        result == *repo,
        "focused branch list disagrees with workspace index"
    );
    println!(
        "Auth {:?}, index {:?} ({} repositories), focus {:?}",
        auth,
        index,
        repos.len(),
        timer.elapsed() - auth - index
    );
}

#[test]
#[ignore = "reads one local root from GITLUNEO_TEST_ROOT"]
fn scan_workspace() {
    let root = std::env::var_os("GITLUNEO_TEST_ROOT").unwrap();
    let timer = Instant::now();
    let (paths, skipped) = local::discover(&[root.into()]);
    let scan = timer.elapsed();
    let valid = paths.iter().filter(|p| local::inspect(p).is_ok()).count();
    println!(
        "Discovery {:?}, {} inspected in {:?}, {} skipped",
        scan,
        valid,
        timer.elapsed() - scan,
        skipped
    );
    assert_eq!(paths.len(), valid);
}

#[test]
#[ignore = "read-only local graph timings on the busiest checkout under GITLUNEO_TEST_ROOT"]
fn local_graph_and_cached_filter() {
    use gitluneo::{
        history::{Source, Tip},
        model::Repo,
    };
    let root = std::env::var_os("GITLUNEO_TEST_ROOT").unwrap();
    let (paths, _) = local::discover(&[root.into()]);
    let Some(repo) = paths
        .iter()
        .filter_map(|p| local::inspect(p).ok())
        .filter(|l| !l.heads.is_empty())
        .max_by_key(|l| l.heads.len())
    else {
        return;
    };
    let path = repo.path.clone();
    let repo = Repo {
        copies: vec![repo],
        ..Default::default()
    };
    let tips = Tip::from_branches(&repo.branches(0));
    if tips.iter().any(|t| t.source == Source::Tracking) {
        time_graph(
            &path,
            tips.iter()
                .filter(|t| t.source == Source::Pc)
                .cloned()
                .collect(),
        );
    }
    assert_eq!(repo.reference_count(0), tips.len());
    time_graph(&path, tips);
}

fn time_graph(path: &std::path::Path, tips: Vec<gitluneo::history::Tip>) {
    use gitluneo::{
        history::History,
        loader::Load,
        worker::{Event, Workers},
    };
    use std::time::Duration;
    let mut work = Workers::start(&egui::Context::default());
    let mut h = History::new(tips.clone());
    let limit = gitluneo::loader::local_depth(&tips);
    let load = Load {
        comparison: None,
        repo: None,
        path: Some(path.to_path_buf()),
        tips,
        cursors: Default::default(),
        limit,
        account: String::new(),
        offline: true,
    };
    let start = Instant::now();
    let ticket = work.loader.fetch(load, work.port.clone());
    loop {
        match work.rx.recv_timeout(Duration::from_secs(30)).unwrap() {
            Event::HistoryPart(id, piece) if id == ticket => h.receive(piece, limit),
            Event::HistoryDone(id, err) if id == ticket => {
                assert!(err.is_none(), "{err:?}");
                break;
            }
            _ => {}
        }
    }
    let elapsed = start.elapsed();
    let before = h.rows.len();
    let mut timings = Vec::new();
    for j in 0..32 {
        let start = Instant::now();
        h.toggle((j / 2) % h.tips.len());
        timings.push(start.elapsed());
    }
    timings.sort();
    assert_eq!(h.rows.len(), before);
    assert!(h.tips.iter().all(|t| h.loaded(&t.oid)));
    println!(
        "Local graph {} refs, {} commits, {} rails, loaded in {:?}, median cached toggle {:?}",
        h.tips.len(),
        h.rows.len(),
        h.rails.len(),
        elapsed,
        timings[16]
    );
}
