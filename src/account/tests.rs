use super::*;
#[test]
fn failed_permission_change_keeps_local_workspace_paused() {
    let ctx = Context::default();
    let mut a = signed_in(&ctx);
    a.prefs.gcm = true;
    a.write_enabled = true;
    a.work.port.send(Event::AccessChanged(Err("vault".into())));
    a.tick(&ctx);
    assert!(a.prefs.offline && !a.prefs.gcm && !a.write_enabled);
    assert!(a.prefs.stars.contains("alice/private"));
    assert_eq!(a.snap.login, "alice");
}

#[test]
fn gcm_cancellation_keeps_choice_and_success_leaves_the_picker() {
    let ctx = Context::default();
    let mut a = signed_in(&ctx);
    a.prefs.offline = true;
    a.accounts = Some(Picker::migration(&a.work));
    for fail in [true, false] {
        let p = a.accounts.as_mut().unwrap();
        p.listed(Ok(vec![]), false);
        assert!(p.missing_git);
        p.listed(Ok(vec![]), true);
        assert!(!p.missing_git);
        p.flow = Some(auth::SignIn::new(auth::Method::Browser));
        p.connecting = Some(String::new());
        a.refresh.busy = true;
        a.work.port.send(Event::Sync(if fail {
            Err("Cancelled".into())
        } else {
            Ok(("alice".into(), a.snap.remotes.clone(), false))
        }));
        a.tick(&ctx);
        assert!(!a.refresh.busy && !a.write_enabled);
        if fail {
            let p = a.accounts.as_ref().unwrap();
            assert!(p.flow.is_none() && p.connecting.is_none());
            assert_eq!(p.problem, "Cancelled");
            assert!(a.prefs.offline);
        }
    }
    assert!(a.prefs.gcm && !a.prefs.offline && a.accounts.is_none());
    assert_eq!(a.page, Page::Home);
    assert!(a.prefs.stars.contains("alice/private"));
}

#[test]
fn pat_profile_is_never_treated_as_a_git_login() {
    let mut prefs: Settings =
        serde_json::from_str(r#"{"fine_grained":true,"onboarded":true}"#).unwrap();
    let snap = Snapshot {
        login: "demo".into(),
        ..Default::default()
    };
    assert!(prepare_session(&mut prefs, &snap));
    assert!(prefs.offline && !prefs.gcm);
}
#[test]
fn old_account_requires_consent_before_any_background_fetch() {
    let mut prefs = Settings::default();
    let snapshot = Snapshot {
        login: "demo".into(),
        ..Default::default()
    };
    assert!(prepare_session(&mut prefs, &snapshot));
    assert!(prefs.offline && prefs.onboarded);
    assert_eq!(prefs.account, "demo");
    prefs.gcm = true;
    prefs.offline = false;
    assert!(!prepare_session(&mut prefs, &snapshot));
    assert!(!prefs.offline);
}

#[test]
fn scope_changes_keep_favorites_but_clear_removed_repositories() {
    let ctx = Context::default();
    let mut a = signed_in(&ctx);
    for write in [false, true, false] {
        a.accounts = Some(Picker {
            connecting: Some(String::new()),
            ..Default::default()
        });
        a.refresh.busy = true;
        a.work.port.send(Event::Sync(Ok((
            "alice".into(),
            vec![Remote {
                full: "alice/private".into(),
                ..Default::default()
            }],
            write,
        ))));
        a.tick(&ctx);
        assert!(a.accounts.is_none() && a.prefs.gcm);
        assert_eq!(a.write_enabled, write);
        assert!(a.prefs.stars.contains("alice/private"));
        assert_eq!(a.prefs.roots.len(), 1);
    }
    a.work
        .port
        .send(Event::Sync(Ok(("alice".into(), vec![], false))));
    a.tick(&ctx);
    assert!(a.snap.remotes.is_empty() && a.snap.changes.is_empty());
}
fn signed_in(ctx: &Context) -> App {
    let mut a = App::new(ctx);
    a.snap.replace_remote(
        "alice".into(),
        vec![Remote {
            full: "alice/private".into(),
            ..Default::default()
        }],
    );
    a.prefs.account = "alice".into();
    a.prefs.offline = false;
    a.prefs.stars.insert("alice/private".into());
    a.prefs.roots.push("example".into());
    a.snap.changes.push(Change {
        full: "alice/private".into(),
        what: "test".into(),
        branch: "topic".into(),
        at: 1,
        tip: None,
    });
    a.rebuild();
    a
}
fn switch(a: &mut App, ctx: &Context, result: Result<(String, Vec<Remote>), String>) {
    a.accounts = Some(Picker {
        connecting: Some("bob".into()),
        ..Default::default()
    });
    a.refresh.busy = true;
    a.work.port.send(Event::Sync(
        result.map(|(user, repos)| (user, repos, false)),
    ));
    a.tick(ctx);
}
#[test]
fn switching_accounts_replaces_only_the_github_cache() {
    let ctx = Context::default();
    let mut app = signed_in(&ctx);
    switch(
        &mut app,
        &ctx,
        Ok((
            "bob".into(),
            vec![Remote {
                full: "bob/repo".into(),
                ..Default::default()
            }],
        )),
    );
    assert_eq!(app.snap.login, "bob");
    assert_eq!(app.repos.len(), 1);
    assert_eq!(app.repos[0].full(), "bob/repo");
    assert!(app.prefs.stars.is_empty() && app.snap.changes.is_empty());
    assert_eq!(app.prefs.roots.len(), 1);
    assert!(app.accounts.is_none());
}
#[test]
fn failed_or_mismatched_selection_does_not_replace_an_existing_account() {
    let ctx = Context::default();
    let mut app = signed_in(&ctx);
    for answer in [Err("No network".into()), Ok(("other".into(), vec![]))] {
        switch(&mut app, &ctx, answer);
        assert_eq!(app.snap.login, "alice");
        assert_eq!(app.prefs.account, "alice");
        assert!(!app.accounts.as_ref().unwrap().problem.is_empty());
        assert_eq!(app.repos[0].full(), "alice/private");
    }
}
#[test]
fn disconnect_blocks_silent_login_and_reset_forgets_folders() {
    let ctx = Context::default();
    let mut app = signed_in(&ctx);
    app.local_mode(false);
    app.sync();
    assert!(!app.refresh.busy && app.prefs.offline);
    assert!(app.prefs.account.is_empty() && app.snap.remotes.is_empty());
    assert!(app.prefs.onboarded && app.prefs.roots.len() == 1);
    app.local_mode(true);
    assert!(app.prefs.roots.is_empty() && !app.prefs.onboarded);
    assert!(app.accounts.is_some());
}
