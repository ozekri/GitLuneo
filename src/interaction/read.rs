use super::*;

impl Harness {
    fn push(&mut self, name: &str, n: usize) {
        let mut next = self.app.snap.remotes[0].clone();
        next.heads.insert(name.into(), sha(n));
        assert!(
            self.app
                .inbox
                .refresh_remote(&self.app.prefs, &mut self.app.snap, next)
        );
        self.app.rebuild();
    }
    fn at(&mut self, t: f64) {
        self.input(vec![], Some(t), true);
    }
}

#[test]
fn activity_click_reads_the_opened_event_immediately() {
    let mut h = Harness::new();
    h.push("main", 1);
    h.push("feature", 2);
    h.click(95., 230.);
    assert_eq!(h.app.inbox.unread(), 2);
    h.click(463., 218.);
    assert_eq!(h.app.branch_name(), "feature");
    assert_eq!(h.app.inbox.unread(), 1);
}

#[test]
fn visibility_requires_continuous_focus_without_dialogs_or_filters() {
    let mut h = Harness::new();
    h.push("main", 1);
    h.app.page = Page::Activity;
    h.at(1.);
    h.input(vec![], Some(1.4), false);
    h.input(vec![], Some(3.), false);
    h.at(4.);
    h.app.feed = activity::Scope::Local;
    h.at(5.);
    h.app.feed = activity::Scope::All;
    h.at(6.);
    h.app.failed_job = Some("test".into());
    h.at(7.);
    h.app.failed_job = None;
    h.at(8.);
    h.app.set_background(true);
    h.app.set_background(false);
    h.at(12.);
    h.at(12.4);
    assert_eq!(h.app.inbox.unread(), 1);
    h.at(12.7);
    assert_eq!(h.app.inbox.unread(), 0);
    assert!(h.app.inbox.pending_at().is_none());
}

#[test]
fn activity_only_reads_visible_rows_and_new_events_get_their_own_delay() {
    let mut h = Harness::new();
    for n in 1..=16 {
        h.push("main", n);
    }
    h.app.page = Page::Activity;
    h.at(1.);
    h.at(1.8);
    let remaining = h.app.inbox.unread();
    assert!(remaining > 0 && remaining < 16, "{remaining} unread");
    h.push("main", 17);
    h.at(2.);
    assert_eq!(h.app.inbox.unread(), remaining + 1);
    h.at(2.7);
    assert_eq!(h.app.inbox.unread(), remaining);
}

#[test]
fn branch_list_does_not_read_filtered_branches_or_previous_tips() {
    let mut h = Harness::new();
    h.push("main", 1);
    h.push("main", 2);
    h.push("other", 3);
    h.app.select("demo/test".into());
    h.app.branch_query = "main".into();
    h.at(1.);
    h.at(2.);
    assert_eq!(h.app.inbox.unread(), 2);
    h.app.branch_query.clear();
    h.at(3.);
    h.at(4.);
    assert_eq!(h.app.inbox.unread(), 1);
}

#[test]
fn visible_history_only_acknowledges_commits_on_the_selected_branch() {
    let mut h = Harness::new();
    h.push("main", 1);
    h.push("main", 2);
    h.push("sibling", 2);
    h.app.open_change("demo/test", "main", None);
    h.app.stop_history();
    h.app.explorer.data.insert(
        vec![(
            sha(2),
            vec![
                Commit {
                    id: sha(2),
                    parents: vec![sha(1)],
                    ..Default::default()
                },
                Commit {
                    id: sha(1),
                    ..Default::default()
                },
            ],
        )],
        80,
    );
    h.at(1.);
    h.at(2.);
    assert_eq!(h.app.inbox.unread(), 1);
}

#[test]
fn update_banner_does_not_read_an_offer_until_it_is_opened() {
    let mut h = Harness::new();
    h.push("main", 1);
    h.app.updates.preview(0);
    h.at(1.);
    h.at(2.);
    assert_eq!(h.app.inbox.unread(), 2);
    h.app.updates.show_offer();
    h.input(vec![], Some(3.), false);
    assert_eq!(h.app.inbox.unread(), 2);
    h.at(4.);
    assert_eq!(h.app.inbox.unread(), 1);
}

#[test]
fn checks_read_only_the_listed_pull_request() {
    let mut h = Harness::new();
    h.app.snap.remotes[0].recent_pulls = Some(vec![2]);
    let mut next = h.app.snap.remotes[0].clone();
    next.recent_pulls = Some(vec![4, 3, 2]);
    h.app
        .inbox
        .refresh_remote(&h.app.prefs, &mut h.app.snap, next);
    h.app.select("demo/test".into());
    h.app.tab = Tab::Checks;
    h.app.checks = Some(Ok(Checks {
        pulls: vec![gitluneo::model::Link {
            id: CheckId::Pull(3),
            title: "Test".into(),
            info: "#3".into(),
            url: String::new(),
            failed: false,
        }],
        ..Default::default()
    }));
    assert_eq!(h.app.inbox.unread(), 2);
    h.at(1.);
    h.at(2.);
    assert_eq!(h.app.inbox.unread(), 1);
}
