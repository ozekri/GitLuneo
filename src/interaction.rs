use super::*;
use egui::Event as Input;
struct Harness {
    ctx: Context,
    app: App,
}
impl Harness {
    fn new() -> Self {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.snap.replace_remote(
            "demo".into(),
            vec![Remote {
                full: "demo/test".into(),
                language: "Rust".into(),
                default_branch: "main".into(),
                heads: [("main".to_owned(), "a".repeat(40))].into(),
                ..Default::default()
            }],
        );
        app.rebuild();
        let mut this = Self { ctx, app };
        this.frame(vec![]);
        this.frame(vec![]);
        this
    }
    fn frame(&mut self, events: Vec<Input>) {
        self.input(events, None, true);
    }
    fn input(&mut self, events: Vec<Input>, time: Option<f64>, focused: bool) {
        let raw = RawInput {
            time,
            focused,
            screen_rect: Some(rect(0., 0., 1250., 810.)),
            events,
            ..Default::default()
        };
        let _ = self.ctx.run(raw, |ctx| self.app.render(ctx));
    }
    fn click(&mut self, x: f32, y: f32) {
        let pos = pos2(x, y);
        self.frame(vec![Input::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Input::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }
}
#[test]
fn updates_banner_opens_the_confirmation_in_both_sidebar_sizes() {
    for compact in [false, true] {
        let mut h = Harness::new();
        h.app.prefs.compact = compact;
        h.app.updates.preview(0);
        h.frame(vec![]);
        h.click(34., 637.);
        assert!(h.app.updates.modal());
        assert!(!h.app.updates.closing());
    }
}
#[test]
fn repository_navigation_and_favorites() {
    let mut h = Harness::new();
    h.click(1193., 389.);
    assert!(h.app.prefs.stars.contains("demo/test"));
    h.click(420., 388.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.selection, "demo/test");
    h.click(366., 370.);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.branch_name(), "main");
    h.click(279., 110.);
    assert_eq!(h.app.page, Page::Home);
    h.click(110., 185.);
    assert_eq!(h.app.page, Page::GraphIndex);
    h.click(95., 230.);
    assert_eq!(h.app.page, Page::Activity);
    h.click(90., 700.);
    assert_eq!(h.app.page, Page::Settings);
}
#[test]
fn filter_switch_and_search() {
    let mut h = Harness::new();
    h.click(438., 285.);
    assert_eq!(h.app.filter, Filter::Local);
    assert!(h.app.visible().is_empty());
    h.click(285., 285.);
    assert_eq!(h.app.filter, Filter::All);
    h.click(378., 33.);
    h.frame(vec![Input::Text("demo rust main".into())]);
    assert_eq!(h.app.query, "demo rust main");
    assert_eq!(h.app.visible(), vec![0]);
    h.frame(vec![Input::Text("nothing".into())]);
    assert!(h.app.visible().is_empty());
}
#[test]
fn failed_refresh_keeps_existing_data() {
    let mut h = Harness::new();
    h.app.prefs.offline = false;
    h.app.work.port.send(Event::Sync(Err("hors ligne".into())));
    h.frame(vec![]);
    assert_eq!(h.app.warning, "hors ligne");
    assert_eq!(h.app.repos[0].branch_count, 1);
    assert_eq!(h.app.snap.login, "demo");
}
#[test]
fn graph_drill_down() {
    let mut h = Harness::new();
    h.click(106., 184.);
    assert_eq!(h.app.page, Page::GraphIndex);
    h.click(309., 293.);
    assert_eq!(h.app.page, Page::Graph);
    assert_eq!(h.app.selection, "demo/test");
    assert_eq!(h.app.explorer.data.active(), 1);
    h.click(265., 35.);
    assert_eq!(h.app.page, Page::GraphIndex);
    h.click(320., 293.);
    h.click(1160., 35.);
    assert_eq!(h.app.tab, Tab::Branches);
    h.click(462., 200.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.branch_name(), "main");
}
#[test]
fn keyboard_open_first_search_result() {
    let mut h = Harness::new();
    h.click(380., 36.);
    h.frame(vec![Input::Text("main".into())]);
    h.frame(vec![Input::Key {
        key: Key::Enter,
        physical_key: Some(Key::Enter),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(h.app.page, Page::Detail);
}

#[test]
fn activity_and_history_remain_single_until_graph_is_opened() {
    let mut h = Harness::new();
    let mut remotes = h.app.snap.remotes.clone();
    remotes[0]
        .heads
        .insert("feature/notes".into(), "f".repeat(40));
    h.app.snap.replace_remote("demo".into(), remotes.clone());
    remotes[0]
        .heads
        .insert("feature/notes".into(), "c".repeat(40));
    h.app.snap.replace_remote("demo".into(), remotes);
    h.app.rebuild();
    h.click(95., 230.);
    assert_eq!(h.app.snap.changes[0].what, "branch_updated");
    h.click(463., 218.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.branch_name(), "feature/notes");
    assert_eq!(h.app.explorer.data.active(), 1);
    // Seed both tips locally so the offline warning does not shift the picker.
    h.app.work.loader.cancel();
    let e = &mut h.app.explorer;
    e.ticket = 0;
    e.loading = false;
    e.problem = None;
    let batch = e
        .data
        .tips
        .iter()
        .map(|t| {
            (
                t.oid.clone(),
                vec![Commit {
                    id: t.oid.clone(),
                    ..Default::default()
                }],
            )
        })
        .collect();
    e.data.insert(batch, 80);
    h.click(459., 201.);
    assert_eq!(h.app.branch_name(), "feature/notes");
    assert_eq!(h.app.explorer.data.active(), 1);
    h.click(303., 201.);
    h.click(459., 201.);
    assert_eq!(h.app.explorer.data.active(), 1);
    assert_eq!(h.app.branch_name(), "feature/notes");
    h.click(1130., 199.);
    assert_eq!(h.app.page, Page::Graph);
    assert_eq!(h.app.explorer.data.active(), 2);
    h.click(273., 201.);
    assert_eq!(h.app.explorer.data.active(), 1);
    h.click(273., 229.);
    assert_eq!(h.app.explorer.data.active(), 0);
    h.click(273., 114.);
    assert_eq!(h.app.explorer.data.active(), 2);
    h.click(461., 229.);
    assert_eq!(h.app.explorer.data.active(), 1);
    assert!(h.app.explorer.data.enabled[1]);
    h.app.leave_graph();
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.branch_name(), "feature/notes");
    assert_eq!(h.app.explorer.data.active(), 1);
}
#[test]
fn deleted_branch_keeps_its_last_known_sha() {
    let mut h = Harness::new();
    let mut remotes = h.app.snap.remotes.clone();
    remotes[0].heads.insert("gone".into(), "b".repeat(40));
    h.app.snap.replace_remote("demo".into(), remotes.clone());
    remotes[0].heads.remove("gone");
    h.app.snap.replace_remote("demo".into(), remotes);
    h.app.rebuild();
    h.click(100., 230.);
    h.click(435., 218.);
    assert_eq!(h.app.branch_name(), "gone");
    assert_eq!(
        h.app.explorer.data.tips[0].source,
        gitluneo::history::Source::Past
    );
    assert_eq!(h.app.explorer.data.tips[0].oid, "b".repeat(40));
    assert_eq!(h.app.explorer.data.active(), 1);
}
#[test]
fn ide_and_branch_actions_are_choosers_until_explicit_confirmation() {
    let mut h = Harness::new();
    h.click(420., 388.);
    h.click(1140., 110.);
    assert!(h.app.dialog.is_some());
    assert!(h.app.running.is_none());
    h.frame(vec![]);
    h.app.dialog = None;
    h.frame(vec![]);
    h.click(1180., 371.);
    assert!(h.app.dialog.is_some());
    assert!(h.app.running.is_none());
}
#[test]
fn dashboard_cards_and_compact_sidebar_navigate() {
    let mut h = Harness::new();
    h.click(300., 200.);
    assert_eq!(h.app.filter, Filter::Cloud);
    h.click(205., 36.);
    assert!(h.app.prefs.compact);
    h.click(34., 182.);
    assert_eq!(h.app.page, Page::GraphIndex);
    h.click(34., 87.);
    assert!(!h.app.prefs.compact);
}

#[test]
fn comparing_two_versions_of_a_branch_excludes_unrelated_tips() {
    let mut h = Harness::new();
    h.app.snap.remotes[0]
        .heads
        .insert("other".into(), "9".repeat(40));
    h.app.snap.locals.push(Local {
        origin: Some("demo/test".into()),
        branch: "main".into(),
        path: "absent-sample".into(),
        heads: [("main".to_owned(), "b".repeat(40))].into(),
        ..Default::default()
    });
    h.app.rebuild();
    h.click(420., 388.);
    h.click(947., 371.);
    assert_eq!(h.app.page, Page::Graph);
    assert_eq!(h.app.explorer.data.tips.len(), 3);
    assert_eq!(h.app.explorer.data.active(), 2);
    assert!(
        h.app
            .explorer
            .data
            .tips
            .iter()
            .zip(&h.app.explorer.data.enabled)
            .all(|(tip, on)| *on == (tip.name == "main"))
    );
}
#[test]
fn local_activity_follows_newest_branch_in_the_correct_checkout() {
    let mut h = Harness::new();
    for index in 0..2 {
        h.app.snap.locals.push(Local {
            origin: Some("demo/test".into()),
            path: format!("absent-{index}").into(),
            branch: "main".into(),
            updated: index + 1,
            newest_branch: "notes".into(),
            heads: [
                ("notes".into(), "d".repeat(40)),
                ("main".into(), "a".repeat(40)),
            ]
            .into(),
            ..Default::default()
        });
    }
    h.app.rebuild();
    h.click(95., 230.);
    h.click(438., 218.);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.copy, 1);
    assert!(h.app.tracks_local());
    assert_eq!(h.app.branch_name(), "notes");
}
#[test]
fn switching_repository_discards_old_history_responses() {
    let mut h = Harness::new();
    h.click(420., 388.);
    h.click(366., 370.);
    let ticket = h.app.explorer.ticket;
    h.app.select("demo/test".into());
    h.app
        .work
        .port
        .send(Event::HistoryDone(ticket, Some("old error".into())));
    h.frame(vec![]);
    assert!(h.app.explorer.problem.is_none());
}
#[test]
fn search_and_branch_navigation_jump_without_a_network_request() {
    let mut h = Harness::new();
    h.app.snap.remotes[0]
        .heads
        .insert("dev".into(), "b".repeat(40));
    h.app.rebuild();
    h.click(420., 388.);
    h.click(1130., 198.);
    assert_eq!(h.app.page, Page::Graph);
    h.app.stop_history();
    let e = &mut h.app.explorer;
    e.problem = None;
    let a = "a".repeat(40);
    let b = "b".repeat(40);
    let common = Commit {
        id: "f".repeat(40),
        title: "Base".into(),
        at: 1,
        ..Default::default()
    };
    let batch = [a, b]
        .into_iter()
        .enumerate()
        .map(|(i, id)| {
            (
                id.clone(),
                vec![
                    Commit {
                        id,
                        title: "Sample".into(),
                        at: i as i64 + 2,
                        parents: vec![common.id.clone()],
                        ..Default::default()
                    },
                    common.clone(),
                ],
            )
        })
        .collect();
    e.data.insert(batch, 80);
    h.frame(vec![]);
    h.click(747., 117.);
    h.frame(vec![Input::Text("Samp".into())]);
    assert!(h.app.explorer.has_highlight(&"b".repeat(40)));
    h.frame(vec![press(Key::Enter)]);
    assert!(h.app.explorer.has_highlight(&"a".repeat(40)));
    h.frame(vec![press(Key::Escape)]);
    assert_eq!(h.app.page, Page::Graph);
    assert!(!h.app.explorer.has_highlight(&"a".repeat(40)));
    h.click(340., 229.);
    assert!(h.app.explorer.has_highlight(&"b".repeat(40)));
    assert_eq!(h.app.explorer.data.active(), 2);
    assert!(!h.app.explorer.loading);
    h.click(777., 189.);
    assert!(h.app.explorer.inspector.is_some());
}

fn press(key: Key) -> Input {
    Input::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn graph_search_opens_a_repository_and_escape_restores_the_filtered_index() {
    let mut h = Harness::new();
    h.click(95., 185.);
    h.click(404., 36.);
    h.frame(vec![Input::Text("demo".into())]);
    h.frame(vec![press(Key::Enter)]);
    assert_eq!(h.app.page, Page::Graph);
    assert_eq!(h.app.selection, "demo/test");
    h.frame(vec![press(Key::Escape)]);
    assert_eq!(h.app.page, Page::GraphIndex);
    assert_eq!(h.app.query, "demo");
}

#[test]
fn branch_dropdown_selects_one_reference_and_can_be_closed_without_leaving() {
    let mut h = Harness::new();
    h.app.snap.remotes[0]
        .heads
        .insert("feature/notes".into(), "9".repeat(40));
    h.app.rebuild();
    h.click(392., 385.);
    h.click(456., 201.);
    assert_eq!(h.app.branch_name(), "main");
    assert_eq!(h.app.explorer.data.active(), 1);
    h.click(308., 263.);
    assert!(h.app.explorer.branch_menu);
    h.frame(vec![Input::Text("feature".into())]);
    h.frame(vec![press(Key::Enter)]);
    h.frame(vec![]);
    assert_eq!(h.app.branch_name(), "feature/notes");
    assert_eq!(h.app.explorer.data.active(), 1);
    assert!(!h.app.explorer.branch_menu);
    h.click(308., 263.);
    assert!(h.app.explorer.branch_menu);
    h.frame(vec![press(Key::Escape)]);
    h.frame(vec![]);
    assert!(!h.app.explorer.branch_menu);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.branch_name(), "feature/notes");
}

#[test]
fn deleted_tip_survives_round_trip_through_graph_and_never_targets_a_live_branch() {
    let mut h = Harness::new();
    h.app.page = Page::Activity;
    let sha = "d".repeat(40);
    h.app.open_change("demo/test", "deleted", Some(&sha));
    h.frame(vec![]);
    h.click(1130., 199.);
    assert_eq!(h.app.page, Page::Graph);
    assert_eq!(h.app.explorer.data.tips.len(), 1);
    h.frame(vec![press(Key::Escape)]);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.branch_name(), "deleted");
    assert_eq!(h.app.tracked.as_ref().unwrap().oid, sha);
    assert!(!h.app.tracked_available());
    h.click(1125., 110.);
    assert!(h.app.dialog.is_none());
}

#[test]
fn compact_linear_history_expands_hidden_rows_and_keeps_all_tips_loaded() {
    let mut h = linear_graph();
    assert_eq!(h.app.explorer.data.landmarks, [0, 43, 79, 99]);
    h.click(1180., 224.);
    assert!(h.app.explorer.has_highlight(&sha(99)));
    assert_eq!(h.app.explorer.data.active(), 3);
    h.click(643., 117.);
    h.click(752., 117.);
    h.frame(vec![Input::Text("Step 45".into())]);
    assert!(h.app.explorer.has_highlight(&sha(45)));
    assert!(!h.app.explorer.loading);
    assert!(h.app.explorer.inspector.is_none());
}

#[test]
fn graph_refresh_preserves_checked_references_when_pc_and_github_diverge() {
    let mut h = Harness::new();
    h.app.snap.remotes[0]
        .heads
        .insert("other".into(), "d".repeat(40));
    h.app.snap.locals.push(Local {
        origin: Some("demo/test".into()),
        path: "missing-local".into(),
        branch: "main".into(),
        heads: [("main".into(), "a".repeat(40))].into(),
        ..Default::default()
    });
    h.app.rebuild();
    h.click(95., 185.);
    h.click(320., 293.);
    h.app.stop_history();
    assert_eq!(h.app.explorer.data.tips[0].label(), "main");
    assert_eq!(h.app.explorer.data.tips[1].label(), "origin/main");
    h.app.explorer.data.toggle(2);
    h.app.snap.locals[0]
        .heads
        .insert("main".into(), "f".repeat(40));
    h.app.rebuild();
    assert!(h.app.explorer.stale);
    h.frame(vec![]);
    h.click(601., 102.);
    assert_eq!(h.app.explorer.data.tips.len(), 3);
    assert_eq!(h.app.explorer.data.enabled, [true, true, false]);
    assert!(!h.app.explorer.stale);
}

#[test]
fn two_distant_tips_are_both_visible_in_the_automatic_summary() {
    let mut h = linear_graph();
    h.click(273., 263.);
    assert_eq!(h.app.explorer.data.landmarks, [0, 43, 99]);
    h.click(567., 223.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.branch_name(), "work");
    h.click(279., 110.);
    assert_eq!(h.app.page, Page::Graph);
    assert_eq!(h.app.explorer.data.enabled, [true, true, false]);
    h.click(567., 223.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.branch_name(), "work");
}

#[test]
fn label_opens_just_that_branch_and_back_restores_the_exact_graph_position() {
    let mut h = linear_graph();
    // Test the full commit list, including its scroll offset, independently
    // of the automatic summary for widely separated branch positions.
    h.click(551., 116.);
    assert_eq!(h.app.explorer.data.tips[1].name, "work");
    h.click(273., 263.);
    assert_eq!(h.app.explorer.data.enabled, [true, true, false]);
    h.click(337., 229.);
    assert!(h.app.explorer.has_highlight(&sha(57)));
    h.click(567., 257.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.tab, Tab::History);
    assert_eq!(h.app.branch_name(), "work");
    assert_eq!(h.app.explorer.data.active(), 1);
    assert!(h.app.explorer.inspector.is_none());
    h.click(279., 110.);
    assert_eq!(h.app.page, Page::Graph);
    assert_eq!(h.app.explorer.data.enabled, [true, true, false]);
    assert!(h.app.explorer.has_highlight(&sha(57)));
    assert!(!h.app.explorer.loading);
    h.click(567., 257.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.branch_name(), "work");
}

fn sha(n: usize) -> String {
    format!("{n:040x}")
}

fn linear_graph() -> Harness {
    let mut h = Harness::new();
    h.app.snap.remotes[0].heads = [
        ("main".into(), sha(100)),
        ("work".into(), sha(57)),
        ("work-archive".into(), sha(21)),
    ]
    .into();
    h.app.rebuild();
    h.click(95., 185.);
    h.click(320., 293.);
    h.app.stop_history();
    let e = &mut h.app.explorer;
    e.problem = None;
    let batch = [100, 57, 21]
        .into_iter()
        .map(|n| {
            (
                sha(n),
                (1..=n)
                    .rev()
                    .map(|j| Commit {
                        id: sha(j),
                        title: format!("Step {j}"),
                        at: j as i64,
                        parents: if j > 1 { vec![sha(j - 1)] } else { vec![] },
                        ..Default::default()
                    })
                    .collect(),
            )
        })
        .collect();
    e.data.insert(batch, 120);
    h.frame(vec![]);

    h
}

#[test]
fn footer_counts_navigate_to_a_merge_and_the_common_base() {
    let mut h = Harness::new();
    h.click(106., 184.);
    h.click(309., 293.);
    h.app.stop_history();
    let e = &mut h.app.explorer;
    e.problem = None;
    let head = "a".repeat(40);
    let node = |id: String, parents: Vec<String>, at| Commit {
        id,
        parents,
        at,
        title: format!("Step {at}"),
        ..Default::default()
    };
    e.data.insert(
        vec![(
            head.clone(),
            vec![
                node(head.clone(), vec![sha(3), sha(2)], 4),
                node(sha(3), vec![sha(1)], 3),
                node(sha(2), vec![sha(1)], 2),
                node(sha(1), vec![], 1),
            ],
        )],
        80,
    );
    h.frame(vec![]);
    h.click(620., 770.);
    assert!(h.app.explorer.has_highlight(&head));
    h.click(705., 770.);
    assert!(h.app.explorer.has_highlight(&sha(1)));
    assert!(h.app.explorer.inspector.is_none());
}

#[test]
fn commit_navigation_uses_visible_rows_and_respects_the_search_field() {
    let mut h = linear_graph();
    h.frame(vec![press(Key::ArrowDown)]);
    assert!(h.app.explorer.has_highlight(&sha(100)));
    h.frame(vec![press(Key::ArrowDown)]);
    assert!(h.app.explorer.has_highlight(&sha(57)));
    h.frame(vec![press(Key::End)]);
    assert!(h.app.explorer.has_highlight(&sha(1)));
    h.frame(vec![press(Key::Home)]);
    assert!(h.app.explorer.has_highlight(&sha(100)));
    h.frame(vec![press(Key::Enter)]);
    assert_eq!(h.app.explorer.inspector, Some(sha(100)));
    h.frame(vec![press(Key::Escape)]);
    h.frame(vec![]);
    h.click(750., 116.);
    h.frame(vec![Input::Text("Step 45".into())]);
    h.frame(vec![press(Key::ArrowDown)]);
    assert!(h.app.explorer.has_highlight(&sha(45)));
}

#[test]
fn identical_local_and_origin_labels_share_a_single_node_but_open_separate_histories() {
    use gitluneo::history::Source;
    let mut h = Harness::new();
    let oid = "a".repeat(40);
    h.app.snap.locals.push(Local {
        origin: Some("demo/test".into()),
        path: "missing-sample".into(),
        branch: "main".into(),
        heads: [("main".to_owned(), oid.clone())].into(),
        tracking: [("main".to_owned(), oid.clone())].into(),
        ..Default::default()
    });
    h.app.rebuild();
    h.click(95., 185.);
    h.click(320., 293.);
    h.app.stop_history();
    let e = &mut h.app.explorer;
    e.problem = None;
    e.data.insert(
        vec![(
            oid.clone(),
            vec![Commit {
                id: oid,
                ..Default::default()
            }],
        )],
        80,
    );
    h.frame(vec![]);
    let data = &h.app.explorer.data;
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].labels, [0, 1]);
    assert_eq!(data.tips[0].label(), "main");
    assert_eq!(data.tips[1].label(), "origin/main");
    h.click(648., 189.);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.tracked.as_ref().unwrap().source, Source::GitHub);
    assert_eq!(h.app.branch_name(), "main");
    assert_eq!(h.app.explorer.data.enabled, [false, true]);
    h.click(280., 109.);
    h.click(564., 189.);
    assert_eq!(h.app.tracked.as_ref().unwrap().source, Source::Pc);
    assert_eq!(h.app.explorer.data.enabled, [true, false]);
    h.click(280., 109.);
    h.click(273., 229.);
    assert_eq!(h.app.explorer.data.rows[0].labels, [0]);
    assert_eq!(h.app.explorer.data.active(), 1);
    assert!(!h.app.explorer.loading);
}

#[test]
fn branch_list_distinguishes_last_fetch_live_server_and_local_without_enabling_stale_actions() {
    use gitluneo::history::Source;
    let mut h = Harness::new();
    h.app.snap.locals.push(Local {
        origin: Some("demo/test".into()),
        path: "missing-sample".into(),
        branch: "main".into(),
        heads: [("main".to_owned(), sha(2))].into(),
        tracking: [("main".to_owned(), sha(1)), ("old/name".to_owned(), sha(3))].into(),
        ..Default::default()
    });
    h.app.rebuild();
    h.click(420., 388.);
    assert_eq!(h.app.current_branches.len(), 2);
    assert_eq!(h.app.history_tips().len(), 4);
    h.click(352., 385.);
    let tracked = h.app.tracked.as_ref().unwrap();
    assert_eq!(
        (tracked.label(), tracked.oid.clone()),
        ("origin/main".into(), sha(1))
    );
    assert_eq!(tracked.source, Source::Tracking);
    assert!(!h.app.tracked_available());
    h.click(1160., 261.);
    assert!(h.app.dialog.is_none());
    h.click(315., 202.);
    h.click(820., 372.);
    let tracked = h.app.tracked.as_ref().unwrap();
    assert_eq!(tracked.source, Source::Live);
    assert_eq!(tracked.oid, "a".repeat(40));
    let before = h.app.tracked.clone();
    h.click(315., 202.);
    h.click(1190., 435.);
    assert!(h.app.dialog.is_none());
    assert_eq!(h.app.tracked, before);
    h.click(364., 433.);
    let tracked = h.app.tracked.as_ref().unwrap();
    assert_eq!(
        (tracked.label(), tracked.oid.clone()),
        ("origin/old/name".into(), sha(3))
    );
    assert!(!h.app.tracked_available());
}

#[test]
fn repository_with_only_cached_origin_refs_opens_its_history_offline() {
    let mut h = Harness::new();
    h.app.snap.remotes.clear();
    h.app.snap.locals.push(Local {
        origin: Some("demo/test".into()),
        path: "missing-sample".into(),
        tracking: [("a/topic".to_owned(), sha(22))].into(),
        ..Default::default()
    });
    h.app.rebuild();
    assert_eq!(h.app.repos[0].branch_count, 1);
    h.click(420., 388.);
    h.click(462., 200.);
    let tracked = h.app.tracked.as_ref().unwrap();
    assert_eq!(tracked.label(), "origin/a/topic");
    assert!(!tracked.online());
    assert!(!h.app.tracked_available());
    assert_eq!(h.app.explorer.data.tips.len(), 1);
}

#[test]
fn filtered_select_all_hides_origin_without_touching_local_refs() {
    let mut h = Harness::new();
    h.app.snap.remotes[0].heads.insert("work".into(), sha(5));
    h.app.snap.locals.push(Local {
        origin: Some("demo/test".into()),
        path: "missing-sample".into(),
        branch: "main".into(),
        heads: [("main".to_owned(), "a".repeat(40)), ("work".into(), sha(5))].into(),
        ..Default::default()
    });
    h.app.rebuild();
    h.click(95., 185.);
    h.click(320., 293.);
    h.app.stop_history();
    let e = &mut h.app.explorer;
    e.problem = None;
    e.data.insert(
        ["a".repeat(40), sha(5)]
            .into_iter()
            .map(|id| {
                (
                    id.clone(),
                    vec![Commit {
                        id,
                        ..Default::default()
                    }],
                )
            })
            .collect(),
        80,
    );
    h.frame(vec![]);
    h.click(375., 153.);
    h.frame(vec![Input::Text("origin/".into())]);
    h.click(273., 114.);
    assert_eq!(h.app.explorer.data.enabled, [true, false, true, false]);
    assert_eq!(h.app.explorer.data.rows.len(), 2);
    assert!(!h.app.explorer.loading);
    h.click(273., 114.);
    assert_eq!(h.app.explorer.data.active(), 4);
    assert!(!h.app.explorer.loading);
}

#[test]
fn commit_inspector_can_open_a_third_reference_on_the_same_dot() {
    let mut h = Harness::new();
    let oid = "a".repeat(40);
    h.app.snap.locals.push(Local {
        origin: Some("demo/test".into()),
        path: "missing-sample".into(),
        branch: "main".into(),
        heads: [
            ("main".to_owned(), oid.clone()),
            ("another".into(), oid.clone()),
        ]
        .into(),
        ..Default::default()
    });
    h.app.rebuild();
    h.click(95., 185.);
    h.click(320., 293.);
    h.app.stop_history();
    let e = &mut h.app.explorer;
    e.problem = None;
    e.data.insert(
        vec![(
            oid.clone(),
            vec![
                Commit {
                    id: oid.clone(),
                    title: "Merge event".into(),
                    author: "Example".into(),
                    parents: vec![sha(2), sha(1)],
                    ..Default::default()
                },
                Commit {
                    id: sha(1),
                    title: "Left".into(),
                    ..Default::default()
                },
                Commit {
                    id: sha(2),
                    title: "Right".into(),
                    ..Default::default()
                },
            ],
        )],
        80,
    );
    h.frame(vec![]);
    assert_eq!(h.app.explorer.data.rows[0].labels.len(), 3);
    h.click(852., 188.);
    h.frame(vec![]);
    assert_eq!(h.app.explorer.inspector.as_ref(), Some(&oid));
    // The chip position varies with the system font and the inspector contents.
    let target = h
        .ctx
        .read_response(Id::new(("inspect-ref", 2usize)))
        .expect("third branch in the commit inspector");
    assert!(target.interact_rect.is_positive());
    let pos = target.interact_rect.center();
    h.click(pos.x, pos.y);
    assert_eq!(h.app.page, Page::Detail);
    assert_eq!(h.app.branch_name(), "another");
    assert_eq!(h.app.explorer.data.enabled, [false, false, true]);
    assert!(h.app.explorer.inspector.is_none());
    assert!(h.app.explorer.has_highlight(&oid));
    h.click(278., 110.);
    assert_eq!(h.app.explorer.data.active(), 3);
}

#[test]
fn privacy_defaults_to_read_only_and_revocation_can_be_cancelled() {
    let mut h = Harness::new();
    h.app.prefs.gcm = true;
    h.app.prefs.account = "demo".into();
    h.app.page = Page::Settings;
    h.frame(vec![]);
    h.click(388., 288.);
    assert!(!h.app.accounts.as_ref().unwrap().write);
    h.click(718., 440.);
    assert!(h.app.accounts.as_ref().unwrap().write);
    h.click(440., 440.);
    assert!(!h.app.accounts.as_ref().unwrap().write);
    let fake = format!("github_pat_{}", "x".repeat(55));
    h.frame(vec![Input::Paste(fake.clone())]);
    assert!(
        !serde_json::to_string(&(&h.app.prefs, &h.app.snap))
            .unwrap()
            .contains(&fake)
    );
    assert!(!h.app.refresh.busy);
    h.click(396., 649.);
    assert!(h.app.accounts.is_none());
    h.click(1125., 288.);
    assert!(h.app.accounts.is_some());
    h.click(600., 527.);
    assert!(h.app.accounts.is_none());
    assert_eq!(h.app.snap.login, "demo");
}

#[test]
fn settings_switches_language_without_resetting_the_workspace() {
    let mut h = Harness::new();
    h.app.page = Page::Settings;
    h.frame(vec![]);
    h.click(550., 110.);
    assert_eq!(h.app.prefs.language, Some(Language::French));
    h.click(465., 110.);
    assert_eq!(h.app.prefs.language, Some(Language::English));
    assert_eq!(h.app.page, Page::Settings);
    assert_eq!(h.app.snap.login, "demo");
}

#[test]
fn notification_switches_and_test_button_work_in_both_languages() {
    for language in [Language::English, Language::French] {
        let mut h = Harness::new();
        h.app.prefs.language = Some(language);
        h.app.inbox.tray_available = true;
        h.app.page = Page::Notifications;
        h.frame(vec![]);
        h.frame(vec![]);
        let toggle = |h: &mut Harness, key: &str| {
            let row = h
                .ctx
                .read_response(Id::new(("alert", key)))
                .expect("visible switch");
            let pos = row.interact_rect.right_center() - vec2(18., 0.);
            h.click(pos.x, pos.y);
        };
        toggle(&mut h, "keep_running");
        assert!(h.app.prefs.alerts.keep_running);
        toggle(&mut h, "desktop");
        assert!(!h.app.prefs.alerts.desktop);
        toggle(&mut h, "details");
        assert!(!h.app.prefs.alerts.details);
        toggle(&mut h, "desktop");
        toggle(&mut h, "details");
        assert!(h.app.prefs.alerts.details);
        toggle(&mut h, "failures");
        assert!(h.app.prefs.alerts.failures);
        toggle(&mut h, "favorites_only");
        assert!(h.app.prefs.alerts.favorites_only);
        h.click(1130., 110.);
        assert!(h.app.inbox.test_alert);
        h.click(1050., 191.);
        assert!(h.app.inbox.hide);
        h.click(282., 111.);
        assert_eq!(h.app.page, Page::Settings);
    }
    Language::English.activate();
}

#[test]
fn notification_switch_retains_pointer_capture_when_the_label_changes() {
    let mut h = Harness::new();
    h.app.inbox.tray_available = true;
    h.app.page = Page::Notifications;
    h.frame(vec![]);
    let key = Id::new(("alert", "keep_running"));
    let pos = h.ctx.read_response(key).unwrap().interact_rect.center();
    h.frame(vec![Input::PointerMoved(pos)]);
    let button = |pressed| Input::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![button(true)]);
    h.app.prefs.language = Some(Language::French);
    h.frame(vec![button(false)]);
    h.app.prefs.language = Some(Language::English);
    h.frame(vec![]);
    assert!(h.app.prefs.alerts.keep_running && h.ctx.read_response(key).is_some());
}

#[test]
fn activity_branch_base_link_highlights_the_shared_commit_only_in_history() {
    let mut h = Harness::new();
    h.app.snap.remotes[0].heads.insert("topic".into(), sha(39));
    h.app.rebuild();
    h.app.open_change("demo/test", "topic", None);
    h.app.stop_history();
    let data = &mut h.app.explorer.data;
    let commits = (1..=39)
        .rev()
        .map(|i| Commit {
            id: sha(i),
            parents: if i > 1 { vec![sha(i - 1)] } else { vec![] },
            ..Default::default()
        })
        .collect();
    data.insert(vec![(sha(39), commits)], 80);
    data.base = Some(gitluneo::history::base::Base {
        reference: "origin/main".into(),
        oid: sha(7),
        tied: false,
        limited: false,
    });
    h.frame(vec![]);
    h.click(1050., 317.);
    assert!(h.app.explorer.has_highlight(&sha(7)));
    assert_eq!(h.app.explorer.data.rows.len(), 39);
    assert_eq!(h.app.explorer.data.active(), 1);
    assert_eq!(h.app.branch_name(), "topic");
}

mod read;

#[test]
fn separate_check_tabs_reject_late_results_and_keep_links_isolated() {
    let mut h = Harness::new();
    h.app.select("demo/test".into());
    h.frame(vec![]);
    h.click(565., 202.);
    assert_eq!(h.app.tab, Tab::Checks(CheckList::Pulls));
    h.click(674., 202.);
    assert_eq!(h.app.tab, Tab::Checks(CheckList::Actions));
    let run = CheckId::Run { id: 71, attempt: 1 };
    let result = gitluneo::model::Link {
        id: run,
        title: "CI".into(),
        info: "Windows".into(),
        url: "https://github.com/demo/test/actions/runs/71".into(),
        state: CheckState::Success,
    };
    h.app.work.port.send(Event::Checks(
        "demo/test".into(),
        CheckList::Actions,
        Ok(vec![result]),
    ));
    h.app.work.port.send(Event::Checks(
        "demo/test".into(),
        CheckList::Pulls,
        Err("late".into()),
    ));
    h.frame(vec![]);
    assert_eq!(h.app.checks.as_ref().unwrap().as_ref().unwrap()[0].id, run);
    h.click(565., 202.);
    assert_eq!(h.app.tab, Tab::Checks(CheckList::Pulls));
    assert!(matches!(h.app.checks, Some(Err(_))));
}
