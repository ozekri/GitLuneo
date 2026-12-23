use super::*;

fn repo(name: &str, pushed: i64) -> Remote {
    Remote {
        full: format!("demo/{name}"),
        pushed,
        heads: [("main".into(), "a".repeat(40))].into(),
        ..Default::default()
    }
}

fn workspace() -> App {
    let mut app = App::new(&Context::default());
    app.prefs.account = "demo".into();
    app.prefs.offline = false;
    app.snap
        .replace_remote("demo".into(), vec![repo("a", 1), repo("b", 2)]);
    app.snap.synced = 42;
    app.rebuild();
    app
}

#[test]
fn targeted_refresh_keeps_other_rows_and_reindexes_the_selected_repo() {
    let mut app = workspace();
    let other = app.repos[0].clone();
    app.select("demo/a".into());
    let mut next = repo("a", 3);
    next.heads.insert("topic".into(), "b".repeat(40));
    app.work
        .port
        .send(Event::Focus(next.full.clone(), Ok(next)));
    app.handle_events(Instant::now());
    assert_eq!(app.snap.synced, 42);
    assert_eq!(app.repos[0].full(), "demo/a");
    assert_eq!(app.repos[0].branch_count, 2);
    assert!(app.repos[0].search.contains("origin/topic"));
    assert!(app.current_branches.iter().any(|b| b.name == "topic"));
    assert!(Arc::ptr_eq(&other, &app.repos[1]));
    assert_eq!(app.inbox.unread(), 1);
}

#[test]
fn local_and_remote_updates_in_one_batch_keep_status_and_reorder_ties() {
    let mut app = workspace();
    let local = Local {
        origin: Some("demo/a".into()),
        path: "copy".into(),
        modified: Some(3),
        updated: 1,
        ..Default::default()
    };
    app.snap.locals.push(local.clone());
    app.rebuild();
    app.work.port.send(Event::Refs(Local {
        modified: None,
        updated: 4,
        ..local
    }));
    for repo in [repo("b", 4), repo("a", 2)] {
        app.work
            .port
            .send(Event::Focus(repo.full.clone(), Ok(repo)));
    }
    app.handle_events(Instant::now());
    assert_eq!(app.repos[0].full(), "demo/a");
    assert_eq!(app.repos[0].copies[0].modified, Some(3));
    assert!(app.repos[0].attention);
    assert_eq!(app.repos[0].updated, 4);
    assert_eq!(app.repos[1].updated, 4);
}

#[test]
fn old_scan_and_paused_focus_cannot_replace_the_workspace() {
    let mut app = workspace();
    app.prefs.offline = true;
    app.refresh.scanning = true;
    app.work.port.send(Event::Scan(
        vec!["other".into()],
        vec![Local::default()],
        1,
        1,
    ));
    app.work
        .port
        .send(Event::Focus("demo/b".into(), Ok(repo("b", 100))));
    app.handle_events(Instant::now());
    assert!(app.refresh.scanning);
    assert!(app.snap.locals.is_empty());
    assert_eq!(app.repos[0].updated, 2);
}

#[test]
fn failure_backs_off_and_a_success_restores_the_regular_deadlines() {
    let mut app = workspace();
    let now = Instant::now();
    app.work.port.send(Event::Sync(Err("offline".into())));
    app.handle_events(now);
    assert_eq!(app.refresh.due, now + Duration::from_secs(300));
    let now = app.refresh.due;
    app.work
        .port
        .send(Event::Sync(Ok(("demo".into(), vec![repo("a", 2)], false))));
    app.handle_events(now);
    assert_eq!(app.refresh.due, now + Duration::from_secs(120));
    assert_eq!(app.refresh.next_focus, now + Duration::from_secs(30));
    assert!(app.warning.is_empty());
}
