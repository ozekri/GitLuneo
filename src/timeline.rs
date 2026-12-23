use super::*;
mod inspector;
mod lines;
pub(crate) use lines::paint as line_counts;
mod list;
mod picker;
mod rails;
use gitluneo::{
    history::{History, Row, Source, Tip},
    loader::Load,
};

#[derive(Default)]
pub struct Explorer {
    pub data: History,
    pub ticket: u64,
    pub loading: bool,
    pub pending: bool,
    pub stale: bool,
    pub problem: Option<String>,
    pub inspector: Option<String>,
    pub depth: usize,
    query: String,
    /// None selects a condensed view automatically for long, linear histories.
    summary: Option<bool>,
    trace_tip: Option<usize>,
    trace: Trace,
    motion: rails::Motion,
    layout: list::Layout,
    lines: Option<lines::Worker>,
    pub branch_menu: bool,
    first_visible: usize,
    restore_top: Option<String>,
    revision: u64,
    highlight: Option<String>,
    find: Finder,
    jump_to: Option<String>,
}
/// View state only. The commit store stays in the explorer and is shared
/// when crossing from the graph into one branch and back.
pub struct Bookmark {
    all: bool,
    visible: Vec<Tip>,
    filter: String,
    summary: Option<bool>,
    trace: Option<Tip>,
    top: Option<String>,
    highlight: Option<String>,
    copy: usize,
}
fn same_ref(a: &Tip, b: &Tip) -> bool {
    a.name == b.name
        && (a.source == b.source
            || matches!(
                (a.source, b.source),
                (Source::GitHub, Source::Live | Source::Tracking)
                    | (Source::Live | Source::Tracking, Source::GitHub)
            ))
}
impl Bookmark {
    fn new(e: &Explorer, copy: usize) -> Self {
        let h = &e.data;
        Self {
            all: h.active() == h.tips.len(),
            visible: h
                .tips
                .iter()
                .zip(&h.enabled)
                .filter(|(_, on)| **on)
                .map(|(t, _)| t.clone())
                .collect(),
            filter: e.query.clone(),
            summary: e.summary,
            trace: e.trace_tip.and_then(|i| h.tips.get(i).cloned()),
            top: h.rows.get(e.first_visible).map(|r| r.id.clone()),
            highlight: e.highlight.clone(),
            copy,
        }
    }
}

#[derive(Default)]
struct Trace {
    generation: u64,
    start: Option<usize>,
    color: Option<usize>,
    path: Vec<bool>,
    spine: Vec<bool>,
}
impl Trace {
    fn update(&mut self, h: &History, tip: Option<usize>) {
        if self.generation == h.generation && self.start == tip {
            return;
        }
        self.start = tip;
        self.generation = h.generation;
        let root = tip
            .and_then(|i| h.tips.get(i))
            .and_then(|t| h.row_index(&t.oid));
        self.color = root.map(|i| h.rows[i].marker());
        self.path = root.map(|from| h.ancestry(from)).unwrap_or_default();
        self.spine.clear();
        if let Some(mut i) = root {
            self.spine.resize(h.rows.len(), false);
            loop {
                self.spine[i] = true;
                // The first recorded parent may not be loaded yet. Never
                // substitute a merge's other parent as the tracked branch.
                let row = &h.rows[i];
                let Some(&next) = row.parents.first() else {
                    break;
                };
                if h.commits[&row.id].parents.first() != Some(&h.rows[next].id) {
                    break;
                }
                i = next;
            }
        }
    }
    fn marker(&self, i: usize, r: &Row) -> usize {
        self.start
            .filter(|j| r.labels.contains(j) || r.labels.is_empty() && self.on_spine(i))
            .and(self.color)
            .unwrap_or_else(|| r.marker())
    }
    fn on_spine(&self, i: usize) -> bool {
        self.spine.get(i).copied().unwrap_or(false)
    }
    fn contains(&self, i: usize) -> bool {
        self.path.get(i).copied().unwrap_or(true)
    }
}
// Co-located references share the color of their visible node.
fn tip_color(h: &History, i: usize) -> C {
    palette(
        h.row_index(&h.tips[i].oid)
            .map_or(i, |k| h.rows[k].marker()),
    )
}
fn source_text(s: Source) -> &'static str {
    match s {
        Source::Pc => tr!("Local", "Locale"),
        Source::GitHub => "GitHub",
        Source::Tracking => tr!("Last fetch", "Dernier fetch"),
        Source::Live => tr!("GitHub state", "État GitHub"),
        Source::Past => tr!("Last known commit", "Dernier commit connu"),
    }
}
fn glyph(s: Source) -> &'static str {
    match s {
        Source::Pc => ic::GIT_BRANCH,
        Source::GitHub => ic::CLOUD,
        Source::Tracking => ic::CLOUD_ARROW_DOWN,
        Source::Live => ic::GITHUB_LOGO,
        Source::Past => ic::CLOCK_COUNTER_CLOCKWISE,
    }
}
impl App {
    pub fn stop_history(&mut self) {
        self.work.loader.cancel();
        self.explorer.loading = false;
        self.explorer.pending = false;
        self.explorer.ticket = 0;
    }
    pub fn fetch_history(&mut self, repo: &Repo, more: bool) {
        let e = &mut self.explorer;
        let tips = e
            .data
            .tips
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                e.data.enabled[*i]
                    && (!e.data.loaded(&t.oid)
                        || more && e.data.more.contains(&t.oid)
                        || e.data.local_page_short(&t.oid, e.depth))
            })
            .map(|(_, t)| t.clone())
            .collect::<Vec<_>>();
        if !more {
            e.revision += 1;
            e.highlight = None;
        }
        let comparison = if self.page == Page::Detail && !more {
            self.tracked.as_ref().and_then(|tip| {
                gitluneo::history::base::Comparison::new(
                    tip,
                    &e.data.tips,
                    repo.remote
                        .as_ref()
                        .map_or("", |r| r.default_branch.as_str()),
                )
            })
        } else {
            None
        };
        if tips.is_empty() && comparison.is_none() {
            return;
        }
        e.loading = true;
        e.problem = None;
        e.ticket = self.work.loader.fetch(
            Load {
                comparison,
                repo: repo.remote.as_ref().map(|g| g.full.clone()),
                path: repo.copies.get(self.copy).map(|l| l.path.clone()),
                tips,
                limit: e.depth,
                cursors: e.data.cursors.clone(),
                account: self.snap.login.clone(),
                offline: self.prefs.offline,
            },
            self.work.port.clone(),
        );
    }
    fn prepare_history(&mut self, tips: Vec<Tip>, depth: usize) {
        self.stop_history();
        let e = &mut self.explorer;
        let revision = e.revision;
        if e.data.tips != tips || e.depth == 0 {
            *e = Explorer {
                data: History::new(tips),
                depth: depth.max(e.depth),
                revision,
                ..Default::default()
            };
        } else {
            e.depth = depth.max(e.depth);
            e.stale = false;
            e.query.clear();
            e.problem = None;
            e.trace_tip = None;
            e.summary = None;
            e.branch_menu = false;
            e.find = Default::default();
            e.jump_to = None;
            e.first_visible = 0;
            e.restore_top = None;
        }
    }

    pub fn show_graph(&mut self, repo: &Repo, origin: Page, name: Option<&str>) {
        if origin == Page::Detail && name.is_none() && self.saved_graph.is_some() {
            self.back_from_detail();
            return;
        }
        self.graph_origin = origin;
        self.page = Page::Graph;
        self.graph_selection(repo, |t| name.is_none_or(|n| t.name == n));
    }
    fn graph_selection(&mut self, repo: &Repo, enabled: impl Fn(&Tip) -> bool) {
        let tips = self.history_tips();
        // Local walks are inexpensive, but keep the work bounded when a repo
        // has hundreds of branches. Remote page size stays at 80.
        let depth = if repo.on_pc() {
            gitluneo::loader::local_depth(&tips)
        } else {
            80
        };
        self.prepare_history(tips, depth);
        let h = &mut self.explorer.data;
        h.enabled = h.tips.iter().map(enabled).collect();
        h.rebuild();
        self.fetch_history(repo, false);
    }

    pub fn history_tips(&self) -> Vec<Tip> {
        Tip::from_branches(&self.current_branches)
    }
    pub fn branch_name(&self) -> &str {
        self.tracked.as_ref().map_or("", |t| t.name.as_str())
    }
    pub fn tracks_local(&self) -> bool {
        self.tracked
            .as_ref()
            .is_some_and(|t| t.source == Source::Pc)
    }
    pub fn tracked_available(&self) -> bool {
        self.tracked.as_ref().is_some_and(|t| {
            !matches!(t.source, Source::Past | Source::Tracking)
                && self.current_branches.iter().any(|b| {
                    b.name == t.name
                        && if self.tracks_local() {
                            b.local.is_some()
                        } else {
                            b.remote.is_some()
                        }
                })
        })
    }

    pub fn resume_branch(&mut self, repo: &Repo) {
        let branches = self.current_branches.clone();
        if let Some(mut tracked) = self.tracked.clone() {
            if tracked.source == Source::Tracking {
                let latest = self
                    .history_tips()
                    .into_iter()
                    .find(|t| same_ref(&tracked, t));
                self.enter_history(repo, latest.unwrap_or(tracked));
            } else if self.tracked_available()
                && let Some(b) = branches.iter().find(|b| b.name == tracked.name)
            {
                self.history_for(repo, b, self.tracks_local());
            } else {
                // Activity may point to a deleted branch. Remember both the
                // exact SHA and its source when returning from the graph.
                if tracked.online() {
                    tracked.source = Source::Past;
                }
                self.enter_history(repo, tracked);
            }
        } else if let Some(b) = branches.first() {
            self.history_for(repo, b, b.local.is_some());
        } else if let Some(tip) = self.history_tips().into_iter().next() {
            self.enter_history(repo, tip);
        } else {
            self.stop_history();
            self.explorer = Default::default();
        }
    }

    fn enter_history(&mut self, repo: &Repo, requested: Tip) {
        self.page = Page::Detail;
        self.tab = Tab::History;
        let mut tips = self.history_tips();
        let selected = tips
            .iter()
            .position(|v| {
                v.name == requested.name
                    && v.oid == requested.oid
                    && requested.source != Source::Past
                    && v.source == requested.source
            })
            .unwrap_or_else(|| {
                tips.insert(0, requested.clone());
                0
            });
        self.tracked = Some(requested);
        self.prepare_history(tips, 80);
        self.explorer.data.select(Some(selected));
        self.fetch_history(repo, false);
    }

    pub fn origin_history(&mut self, repo: &Repo, b: &Branch) {
        if let Some(oid) = &b.tracking {
            self.enter_history(
                repo,
                Tip {
                    name: b.name.clone(),
                    oid: oid.clone(),
                    source: Source::Tracking,
                },
            );
        } else {
            self.history_for(repo, b, false);
        }
    }

    pub fn history_for(&mut self, repo: &Repo, b: &Branch, local: bool) {
        if b.tracking_only() {
            self.origin_history(repo, b);
            return;
        }
        let Some(id) = (if local { &b.local } else { &b.remote }) else {
            return;
        };
        self.enter_history(
            repo,
            Tip {
                name: b.name.clone(),
                oid: id.clone(),
                source: if local {
                    Source::Pc
                } else {
                    Source::server(b.tracking.as_ref(), id)
                },
            },
        );
    }

    /// Both activity views must select the checkout before comparing its branches.
    pub(super) fn open_local_change(&mut self, key: String, copy: usize, name: &str) {
        self.select_copy(key, copy);
        let Some(repo) = self.current().cloned() else {
            self.page = Page::Activity;
            return;
        };
        let branches = self.current_branches.clone();
        if let Some(b) = branches
            .iter()
            .find(|b| b.name == name && b.local.is_some())
        {
            self.history_for(&repo, b, true);
        } else {
            self.show_graph(&repo, Page::Activity, None);
        }
    }

    pub fn open_change(&mut self, full: &str, name: &str, tip: Option<&str>) {
        self.select(full.to_ascii_lowercase());
        let Some(repo) = self.current().cloned() else {
            self.page = Page::Activity;
            return;
        };
        if name.is_empty() {
            self.show_graph(&repo, Page::Activity, None);
            return;
        }
        let branches = self.current_branches.clone();
        if let Some(b) = branches
            .iter()
            .find(|b| b.name == name && b.remote.is_some())
        {
            self.history_for(&repo, b, false);
        } else if let Some(id) = tip {
            self.enter_history(
                &repo,
                Tip {
                    name: name.into(),
                    oid: id.into(),
                    source: Source::Past,
                },
            );
        } else if let Some(b) = branches.iter().find(|b| b.name == name) {
            self.history_for(&repo, b, true);
            self.note(if b.tracking_only() {
                tr!(
                    "Deleted on GitHub, last fetch",
                    "Branche retirée sur GitHub, dernier fetch"
                )
                .into()
            } else {
                tr!(
                    "Deleted on GitHub, local history",
                    "Branche retirée sur GitHub, historique local"
                )
                .into()
            });
        } else {
            self.show_graph(&repo, Page::Activity, None);
            self.note(tr_format!(
                "“{name}” is no longer available.",
                "« {name} » n’est plus disponible."
            ));
        }
    }

    pub fn remember_graph(&mut self) {
        self.saved_graph = Some(Bookmark::new(&self.explorer, self.copy));
    }

    pub fn back_from_detail(&mut self) {
        if let Some(view) = self.saved_graph.take()
            && let Some(repo) = self.current().cloned()
        {
            if self.graph_origin == Page::Detail {
                self.graph_origin = Page::GraphIndex;
            }
            self.restore_graph(&repo, view);
        } else {
            self.page = self.back;
        }
    }

    fn restore_graph(&mut self, repo: &Repo, view: Bookmark) {
        self.page = Page::Graph;
        if self.copy != view.copy {
            self.copy = view.copy.min(repo.copies.len().saturating_sub(1));
            self.stop_history();
            self.explorer = Default::default();
            self.tracked = None;
            self.compare();
        }
        self.graph_selection(repo, |t| {
            view.all || view.visible.iter().any(|old| same_ref(old, t))
        });
        let e = &mut self.explorer;
        e.query = view.filter;
        e.summary = view.summary;
        e.trace_tip = view
            .trace
            .and_then(|t| e.data.tips.iter().position(|v| same_ref(&t, v)));
        e.restore_top = view.top;
        e.highlight = view.highlight;
    }

    fn refresh_history(&mut self, repo: &Repo) {
        let view = (self.page == Page::Graph).then(|| Bookmark::new(&self.explorer, self.copy));
        self.stop_history();
        self.explorer = Explorer {
            revision: self.explorer.revision,
            depth: self.explorer.depth,
            ..Default::default()
        };
        if let Some(view) = view {
            self.restore_graph(repo, view);
        } else {
            self.resume_branch(repo);
        }
    }

    pub fn timeline(&mut self, ui: &mut Ui, mut r: Rect, repo: &Repo) {
        let graph = self.page == Page::Graph;
        if !graph {
            if self.tracked.is_none() || self.explorer.depth == 0 {
                if self.history_tips().is_empty() && self.tracked.is_none() {
                    empty(
                        ui,
                        r,
                        ic::GIT_BRANCH,
                        tr!("No branches", "Aucune branche"),
                        tr!(
                            "Create a first commit to start the history.",
                            "Crée un premier commit pour commencer l’historique."
                        ),
                    );
                    return;
                }
                self.resume_branch(repo);
            }
            if self.branch_header(ui, r, repo) {
                return;
            }
            r.min.y += 49.;
        }
        let e = &self.explorer;
        let past = !graph
            && self
                .tracked
                .as_ref()
                .is_some_and(|t| t.source == Source::Past);
        if e.stale && !past || e.problem.is_some() {
            let line = rect(r.left(), r.top(), r.width(), 31.);
            fill(ui, line, 6., tint(GOLD, BG, 0.12));
            let msg = self.explorer.problem.as_deref().unwrap_or(tr!(
                "Branches have changed. Click to refresh.",
                "Les branches ont changé. Clique ici pour actualiser."
            ));
            clip(
                ui,
                line.left_center() + vec2(12., 0.),
                line.width() - 50.,
                msg,
                13.,
                GOLD,
                false,
            );
            icon(
                ui,
                line.right_center() - vec2(17., 0.),
                ic::ARROW_CLOCKWISE,
                15.,
                GOLD,
            );
            if hit(ui, line, "history-warning")
                .on_hover_text(msg)
                .clicked()
            {
                self.refresh_history(repo);
                return;
            }
            r.min.y += 40.;
        }
        let mut hover = None;
        if graph {
            let side = (r.width() * 0.235).clamp(195., 270.);
            hover = self.tip_picker(ui, rect(r.left(), r.top(), side, r.height()), repo);
            r.min.x += side + if r.width() > 900. { 14. } else { 10. };
        }
        let e = &mut self.explorer;
        e.trace.update(&e.data, hover.or(e.trace_tip));
        self.commit_list(ui, r, repo);
    }
}
#[cfg(test)]
impl Explorer {
    pub fn has_highlight(&self, id: &str) -> bool {
        self.highlight.as_deref() == Some(id)
    }
}

#[derive(Default)]
struct Finder {
    text: String,
    matches: Vec<usize>,
    current: usize,
    revision: u64,
}

impl Finder {
    fn locate(&mut self, ui: &mut Ui, r: Rect, h: &History) -> Option<usize> {
        let id = Id::new("log-search");
        if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        panel(ui, r, 7., PANEL);
        if focused {
            ui.painter()
                .rect_stroke(r, 7., Stroke::new(1_f32, ACCENT), StrokeKind::Inside);
        }
        icon(
            ui,
            r.left_center() + vec2(16., 0.),
            ic::MAGNIFYING_GLASS,
            14.,
            MUTED,
        );
        let full = r.width() > 278.;
        let space = if self.text.is_empty() {
            8.
        } else if full {
            127.
        } else {
            73.
        };
        let edit = Rect::from_min_max(r.min + vec2(29., 5.), r.max - vec2(space, 4.));
        let res = ui.put(
            edit,
            TextEdit::singleline(&mut self.text)
                .id(id)
                .hint_text(if full {
                    tr!(
                        "Search commits   Ctrl F",
                        "Chercher dans les commits   Ctrl F"
                    )
                } else {
                    "Commit   Ctrl F"
                })
                .frame(false)
                .font(font(12.8, false)),
        );
        let mut dirty = res.changed() || self.revision != h.generation;
        let mut next = res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut prev = next && ui.input(|i| i.modifiers.shift);
        if next {
            res.request_focus();
        }
        if !self.text.is_empty()
            && tool(
                ui,
                Rect::from_center_size(r.right_center() - vec2(15., 0.), Vec2::splat(22.)),
                "clear-find",
                ic::X,
                tr!("Clear", "Effacer"),
                DIM,
            )
        {
            self.text.clear();
            dirty = true;
        }
        if dirty {
            self.revision = h.generation;
            let q = self.text.trim().to_lowercase();
            self.matches.clear();
            self.current = 0;
            if !q.is_empty() {
                for (i, row) in h.rows.iter().enumerate() {
                    let c = &h.commits[&row.id];
                    if row.id.starts_with(&q)
                        || c.author.to_lowercase().contains(&q)
                        || c.title.to_lowercase().contains(&q)
                        || row
                            .labels
                            .iter()
                            .any(|&j| h.tips[j].label().to_lowercase().contains(&q))
                    {
                        self.matches.push(i);
                    }
                }
            }
        }
        if self.text.is_empty() {
            return None;
        }
        if full {
            prev |= tool(
                ui,
                Rect::from_center_size(r.right_center() - vec2(65., 0.), Vec2::splat(23.)),
                "prev",
                ic::CARET_UP,
                tr!("Previous   Shift+Enter", "Précédent   Maj+Entrée"),
                MUTED,
            );
            next |= tool(
                ui,
                Rect::from_center_size(r.right_center() - vec2(40., 0.), Vec2::splat(23.)),
                "next",
                ic::CARET_DOWN,
                tr!("Next   Enter", "Suivant   Entrée"),
                MUTED,
            );
        }
        let n = self.matches.len();
        if n > 0 {
            if prev {
                self.current = (self.current + n - 1) % n;
            } else if next {
                self.current = (self.current + 1) % n;
            }
        }
        let count = if n == 0 {
            "0".into()
        } else {
            format!("{}/{n}", self.current + 1)
        };
        ui.painter().text(
            r.right_center() - vec2(if full { 82. } else { 30. }, 0.),
            Align2::RIGHT_CENTER,
            count,
            font(11.5, true),
            if n == 0 { GOLD } else { ACCENT },
        );
        if dirty || next || prev {
            self.matches.get(self.current).copied()
        } else {
            None
        }
    }
}
impl Explorer {
    pub fn escape_find(&mut self, ctx: &Context) -> bool {
        let id = Id::new("log-search");
        if !ctx.memory(|m| m.has_focus(id)) && self.find.text.is_empty() {
            if !self.query.is_empty() {
                self.query.clear();
                return true;
            }
            if self.trace_tip.take().is_some() || self.highlight.is_some() {
                self.highlight = None;
                return true;
            }
            return false;
        }
        self.find = Default::default();
        self.highlight = None;
        ctx.memory_mut(|m| m.surrender_focus(id));
        true
    }
}

#[cfg(feature = "qa")]
impl Explorer {
    pub fn qa_mode(&mut self, summary: bool) {
        self.summary = Some(summary);
        if !summary && self.data.tips.len() > 1 {
            self.trace_tip = Some(1);
            self.jump_to = Some(self.data.tips[1].oid.clone());
        }
    }
}

#[test]
fn tracing_a_merge_follows_its_first_parent_and_waits_for_missing_parents() {
    let mut h = History::new(vec![Tip {
        name: "main".into(),
        oid: "m".into(),
        source: Source::GitHub,
    }]);
    let node = |id: &str, parents: &[&str]| Commit {
        id: id.into(),
        parents: parents.iter().map(|v| v.to_string()).collect(),
        ..Default::default()
    };
    let mut trace = Trace::default();
    let mut nodes = vec![
        node("m", &["first", "side"]),
        node("side", &["base"]),
        node("base", &[]),
    ];
    h.insert(vec![("m".into(), nodes.clone())], 5);
    trace.update(&h, Some(0));
    assert!(trace.contains(h.row_index("side").unwrap()));
    assert!(trace.on_spine(0));
    assert!(!trace.on_spine(h.row_index("side").unwrap()));
    assert!(!trace.on_spine(h.row_index("base").unwrap()));
    nodes.push(node("first", &["base"]));
    h.insert(vec![("m".into(), nodes)], 5);
    trace.update(&h, Some(0));
    assert!(trace.on_spine(h.row_index("first").unwrap()));
    assert!(trace.on_spine(h.row_index("base").unwrap()));
    assert!(!trace.on_spine(h.row_index("side").unwrap()));
    trace.update(&h, None);
    assert!(trace.spine.is_empty());
}
