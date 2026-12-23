use super::*;

fn repo(hash: &str, numbers: Option<Vec<u64>>) -> Remote {
    Remote {
        full: "team/tool".into(),
        private: true,
        heads: [("main".into(), hash.repeat(40))].into(),
        recent_pulls: numbers,
        ..Default::default()
    }
}
fn local(hash: &str) -> Local {
    Local {
        origin: Some("Team/Tool".into()),
        path: PathBuf::from("test-dir"),
        branch: "main".into(),
        newest_branch: "main".into(),
        updated: now(),
        heads: [("main".into(), hash.repeat(40))].into(),
        ..Default::default()
    }
}
fn item() -> Item {
    Item::new(
        Kind::Remote("branch_updated".into()),
        "team/tool",
        "secret-feature",
        now(),
    )
}

#[test]
fn old_profiles_start_private_and_quit_normally() {
    let prefs: Settings = serde_json::from_str(r#"{"offline":true,"onboarded":true}"#).unwrap();
    let a = &prefs.alerts;
    assert!(!a.keep_running && !a.details && !a.failures);
    assert!(a.desktop && a.local && a.releases);
    let mut changed = prefs;
    changed.alerts.details = true;
    changed.alerts.keep_running = true;
    changed.alerts.branches = false;
    let data = serde_json::to_string(&changed).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&data).unwrap(), changed);
    assert!(!data.contains("unread"));
}

#[test]
fn cold_start_existing_state_reconnect_and_repeat_do_not_raise_alerts() {
    let mut feed = Inbox::default();
    let prefs = Settings::default();
    let mut snap = Snapshot {
        locals: vec![local("a")],
        ..Default::default()
    };
    feed.seed(&prefs, &snap);
    assert_eq!(feed.entries.len(), 1);
    let mut sync = |feed: &mut Inbox, r, connecting| {
        feed.replace_remote(&prefs, &mut snap, "team".into(), vec![r], connecting)
    };
    sync(&mut feed, repo("a", None), false);
    sync(&mut feed, repo("a", Some(vec![12])), false);
    sync(&mut feed, repo("b", Some(vec![13, 12])), true);
    sync(&mut feed, repo("b", Some(vec![13, 12])), false);
    assert_eq!(feed.unread(), 0);
    assert!(feed.pending_at().is_none());
    let mut changed = repo("c", Some(vec![16, 14, 13, 12]));
    changed.heads.insert("next".into(), "f".repeat(40));
    sync(&mut feed, changed.clone(), false);
    assert_eq!(feed.unread(), 4);
    assert!(matches!(
        feed.entries.front().unwrap().kind,
        Kind::Check(CheckId::Pull(16))
    ));
    sync(&mut feed, changed, false);
    assert_eq!(feed.unread(), 4);
    sync(&mut feed, repo("c", Some(vec![16, 14, 13, 12])), false);
    assert_eq!(feed.unread(), 5);
    assert_eq!(feed.entries[0].detail, "next");
    assert_eq!(feed.entries[0].oid, Some("f".repeat(40)));
    let mut restarted = Inbox::default();
    restarted.seed(&prefs, &snap);
    assert_eq!(restarted.unread(), 0);
    assert!(restarted.entries.len() >= 3);
}

#[test]
fn filters_apply_to_feed_queue_and_updates() {
    let mut feed = Inbox::default();
    let mut prefs = Settings::default();
    prefs.alerts.favorites_only = true;
    feed.record(&prefs, item(), true);
    feed.release(&prefs, Some("v0.5.1"));
    feed.release(&prefs, Some("v0.5.1"));
    assert_eq!(feed.unread(), 1);
    prefs.stars.insert("team/tool".into());
    prefs.alerts.branches = false;
    prefs.alerts.pulls = false;
    feed.record(
        &prefs,
        Item::new(Kind::Check(CheckId::Pull(13)), "team/tool", "#13", now()),
        true,
    );
    feed.record(
        &prefs,
        Item::new(
            Kind::Remote("branch_created".into()),
            "team/tool",
            "feature",
            now(),
        ),
        true,
    );
    feed.record(&prefs, item(), true);
    assert_eq!(feed.unread(), 2);
    prefs.stars.clear();
    feed.restrict(
        &prefs,
        &Snapshot {
            remotes: vec![repo("a", None)],
            ..Default::default()
        },
    );
    assert_eq!(feed.unread(), 1);
    prefs.alerts.releases = false;
    feed.restrict(&prefs, &Snapshot::default());
    assert_eq!(feed.unread(), 0);
    assert!(
        feed.balloon(&prefs, false, Instant::now() + GROUP)
            .is_none()
    );
}

#[test]
fn local_commit_ignores_fetch_and_new_name_on_same_tip() {
    let mut feed = Inbox::default();
    let prefs = Settings::default();
    let a = local("a");
    let mut b = local("b");
    feed.local_change(&prefs, &[], &a, &a);
    feed.local_change(&prefs, &[repo("b", None)], &a, &b);
    b.tracking.clone_from(&b.heads);
    feed.local_change(&prefs, &[], &a, &b);
    b.heads.insert("topic".into(), "a".repeat(40));
    feed.local_change(&prefs, &[], &a, &b);
    assert_eq!(feed.unread(), 0);
    b.heads.insert("topic".into(), "c".repeat(40));
    feed.local_change(&prefs, &[], &a, &b);
    assert_eq!(feed.unread(), 1);
    assert_eq!(feed.entries[0].detail, "topic");
    assert_eq!(feed.entries[0].key, "team/tool");
}

#[test]
fn grouped_quiet_private_and_opt_in_detailed_notifications() {
    let mut feed = Inbox::default();
    let mut prefs = Settings::default();
    feed.record(&prefs, item(), true);
    let due = feed.pending_at().unwrap();
    assert!(feed.balloon(&prefs, false, due - GROUP).is_none());
    let body = feed.balloon(&prefs, false, due).unwrap();
    assert!(!body.contains("team/tool") && !body.contains("secret-feature"));
    for _ in 0..4 {
        feed.record(&prefs, item(), true);
    }
    assert!(feed.balloon(&prefs, false, due + GROUP).is_none());
    let next = due + COOLDOWN;
    let body = feed.balloon(&prefs, false, next).unwrap();
    assert!(body.contains('4') && !body.contains("team/tool"));
    prefs.alerts.details = true;
    feed.record(&prefs, item(), true);
    let body = feed.balloon(&prefs, false, next + COOLDOWN).unwrap();
    assert!(body.contains("team/tool") && body.contains("secret-feature"));
    feed.record(&prefs, item(), true);
    assert!(feed.balloon(&prefs, true, next + COOLDOWN * 2).is_none());
    assert!(feed.pending_at().is_none());
    assert_eq!(feed.unread(), 7);
    feed.mark_read();
    assert_eq!(feed.unread(), 0);
    prefs.alerts.desktop = false;
    feed.record(&prefs, item(), true);
    assert!(feed.pending_at().is_none());
    assert_eq!(feed.unread(), 1);
    feed.test_alert = true;
    assert!(feed.balloon(&prefs, true, next).is_some());
    assert!(!feed.test_alert);
}

#[test]
fn bounded_history_reset_stale_replies_and_safe_links() {
    let prefs = Settings::default();
    let mut feed = Inbox::default();
    for _ in 0..400 {
        feed.record(&prefs, item(), true);
    }
    assert_eq!(feed.entries.len(), LIMIT);
    let old_id = feed.entries[0].id;
    feed.reset();
    feed.record(&prefs, item(), false);
    feed.previews(vec![(old_id, LineStats::Unavailable)]);
    assert!(feed.entries[0].lines.is_none());
    assert_eq!(feed.unread(), 0);
    assert!(feed.pending_at().is_none());
    let mut row = Item::new(Kind::Check(CheckId::Pull(42)), "team/tool", "", now());
    assert_eq!(
        github_link(&row).as_deref(),
        Some("https://github.com/team/tool/pull/42")
    );
    row.kind = Kind::Check(CheckId::Run {
        id: 614,
        attempt: 1,
    });
    assert_eq!(
        github_link(&row).as_deref(),
        Some("https://github.com/team/tool/actions/runs/614")
    );
    row.project = "bad/name/../../other".into();
    assert!(github_link(&row).is_none());
}

#[test]
fn keyboard_open_routes_to_exact_remote_and_local_branch() {
    use gitluneo::history::Source;
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    let mut remote = repo("d", None);
    remote.heads.insert("secret-feature".into(), "9".repeat(40));
    let local = local("f");
    app.snap.remotes.push(remote);
    let mut other = local.clone();
    other.path = "other-checkout".into();
    other.heads.insert("main".into(), "c".repeat(40));
    app.snap.locals.extend([other, local.clone()]);
    app.rebuild();
    app.inbox.record(&app.prefs, item(), true);
    let mut action = None;
    let raw = RawInput {
        screen_rect: Some(rect(0., 0., 400., 482.)),
        events: vec![egui::Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        if let Some(cmd) = app.mini(ctx, app.logo.id()) {
            action = Some(cmd);
        }
    });
    let Some(Mini::Go(id)) = action else {
        panic!("Enter should open the top row")
    };
    app.follow_notice(id);
    assert_eq!((app.page, app.tab), (Page::Detail, Tab::History));
    assert_eq!(app.branch_name(), "secret-feature");
    assert_eq!(app.inbox.unread(), 0);
    app.inbox.record(
        &app.prefs,
        Item::local(&local, "main", &"f".repeat(40), now()),
        true,
    );
    app.follow_notice(app.inbox.entries[0].id);
    assert_eq!(app.copy, 1);
    assert_eq!(app.branch_name(), "main");
    assert_eq!(app.tracked.as_ref().unwrap().source, Source::Pc);
    assert_eq!(app.tracked.as_ref().unwrap().oid, "f".repeat(40));
    app.updates.preview(0);
    app.update_tick(&ctx);
    app.follow_notice(app.inbox.entries[0].id);
    assert!(app.updates.modal());
    assert_eq!(app.inbox.unread(), 0);
}

#[test]
fn filters_can_be_undone_but_account_changes_forget_rows_and_requests() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.snap.login = "team".into();
    app.snap.remotes.push(repo("a", None));
    app.inbox.record(&app.prefs, item(), true);
    let id = app.inbox.entries[0].id;
    app.prefs.alerts.favorites_only = true;
    app.alerts_changed();
    assert_eq!(app.inbox.unread(), 0);
    app.favorite("team/tool".into());
    assert!(app.inbox.entries[0].enabled(&app.prefs));
    assert_eq!(app.inbox.unread(), 0);
    app.clear_remote();
    app.inbox.previews(vec![(
        id,
        LineStats::Known {
            added: 13,
            removed: 2,
        },
    )]);
    app.follow_notice(id);
    assert!(app.inbox.entries.is_empty() && app.inbox.pending_at().is_none());
    assert!(app.selection.is_empty() && app.accounts.is_none());
}

#[test]
fn discovered_local_history_stays_bounded_sorted_and_quiet() {
    let mut feed = Inbox::default();
    let prefs = Settings::default();
    let mut repo = local("a");
    for i in 1..=100 {
        repo.updated = i;
        feed.discovered(&prefs, &repo);
    }
    repo.updated = 5;
    feed.discovered(&prefs, &repo);
    assert_eq!(feed.entries.len(), LIMIT);
    assert_eq!(feed.entries.front().unwrap().at, 100);
    assert_eq!(feed.entries.back().unwrap().at, 41);
    assert_eq!(feed.unread(), 0);
    assert!(feed.pending_at().is_none());
}

#[test]
fn the_update_row_always_opens_the_current_offer() {
    let mut feed = Inbox::default();
    let prefs = Settings::default();
    for tag in ["v0.5.1", "v0.5.1", "v0.5.2"] {
        feed.release(&prefs, Some(tag));
    }
    assert_eq!(feed.entries.len(), 1);
    assert_eq!(feed.entries[0].detail, "v0.5.2");
    feed.release(&prefs, None);
    assert!(feed.entries.is_empty());
    assert_eq!(feed.unread(), 0);
}

#[test]
fn targeted_refresh_matches_full_activity_without_replaying_or_advancing_sync() {
    let prefs = Settings::default();
    let mut old = repo("a", Some(vec![5]));
    old.heads.insert("gone".into(), "c".repeat(40));
    let mut new = repo("b", Some(vec![7, 6, 5]));
    new.heads.insert("topic".into(), "f".repeat(40));
    let mut full = Snapshot {
        login: "team".into(),
        synced: 17,
        remotes: vec![
            old,
            Remote {
                full: "team/other".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut one = full.clone();
    let mut all_feed = Inbox::default();
    let mut feed = Inbox::default();
    let other = full.remotes[1].clone();
    all_feed.replace_remote(
        &prefs,
        &mut full,
        "team".into(),
        vec![new.clone(), other.clone()],
        false,
    );
    assert!(feed.refresh_remote(&prefs, &mut one, new.clone()));
    assert_eq!(one.synced, 17);
    assert_eq!(one.remotes, full.remotes);
    assert_eq!(one.remotes[1], other);
    let events = |f: &Inbox| {
        f.entries
            .iter()
            .map(|e| (e.project.clone(), e.detail.clone(), e.oid.clone(), e.unread))
            .collect::<Vec<_>>()
    };
    assert_eq!(events(&feed), events(&all_feed));
    assert_eq!(feed.unread(), 5);
    assert_eq!(one.changes[2].tip, Some("c".repeat(40)));
    assert!(!feed.refresh_remote(&prefs, &mut one, new));
    assert!(!feed.refresh_remote(&prefs, &mut one, Remote::default()));
    assert_eq!(feed.unread(), 5);
}

#[test]
fn focused_updates_respect_both_caps_and_missing_pull_baseline() {
    let mut feed = Inbox::default();
    let prefs = Settings::default();
    let mut snap = Snapshot {
        synced: 1,
        remotes: vec![repo("a", None)],
        ..Default::default()
    };
    let mut r = repo("a", Some(vec![1]));
    for i in 0..550 {
        r.heads.insert(format!("branch-{i}"), "b".repeat(40));
    }
    assert!(feed.refresh_remote(&prefs, &mut snap, r));
    assert_eq!(snap.changes.len(), 500);
    assert_eq!(feed.unread(), LIMIT);
    assert!(
        feed.entries
            .iter()
            .all(|e| matches!(e.kind, Kind::Remote(_)))
    );
}

#[test]
fn legacy_activity_labels_use_the_same_notification_filter() {
    let mut prefs = Settings::default();
    prefs.alerts.pushes = false;
    for label in ["update", "branch_updated", "Branche mise à jour"] {
        let row = Item::new(Kind::Remote(label.into()), "team/tool", "main", 1);
        assert!(!row.enabled(&prefs));
        assert_eq!(row.label(), item().label());
    }
    let unknown = Item::new(Kind::Remote("custom".into()), "team/tool", "x", 1);
    assert!(unknown.enabled(&prefs));
    assert_eq!(unknown.label().2, "custom");
}

#[test]
fn matching_keeps_checkouts_deletions_and_workflow_attempts_separate() {
    let mut copy = local("a");
    let sha = &copy.heads["main"];
    let item = Item::local(&copy, "main", sha, 42);
    assert!(Viewed::Local(&copy.path, "main", sha).matches(&item));
    copy.path = "another-copy".into();
    assert!(!Viewed::Local(&copy.path, "main", sha).matches(&item));
    assert!(!Viewed::Remote("team/tool", "main", sha).matches(&item));
    let mut change = Change {
        at: 50,
        full: "team/tool".into(),
        what: "branch_deleted".into(),
        branch: "main".into(),
        tip: Some(sha.clone()),
    };
    let deleted = Item::remote(&change);
    assert!(!Viewed::Remote("team/tool", "main", sha).matches(&deleted));
    assert!(Viewed::Change(&change).matches(&deleted));
    change.at += 1;
    assert!(!Viewed::Change(&change).matches(&deleted));
    let run = |attempt| CheckId::Run { id: 27, attempt };
    let check = Item::new(Kind::Check(run(2)), "team/tool", "CI", 42);
    assert!(!Viewed::Check("team/other", run(2)).matches(&check));
    assert!(!Viewed::Check("team/tool", run(1)).matches(&check));
    assert!(!Viewed::Check("team/tool", CheckId::Pull(27)).matches(&check));
    assert!(Viewed::Check("team/tool", run(2)).matches(&check));
}
