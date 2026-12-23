use super::rails::{self, Grid};
use super::*;

pub(super) const HEIGHT: f32 = 38.;

enum Link {
    Expand,
    History(usize),
}

struct View<'a> {
    h: &'a History,
    condensed: bool,
}
impl View<'_> {
    fn len(&self) -> usize {
        if self.condensed {
            self.h.landmarks.len()
        } else {
            self.h.rows.len()
        }
    }
    fn at(&self, slot: usize) -> usize {
        if self.condensed {
            self.h.landmarks[slot]
        } else {
            slot
        }
    }
    fn slot(&self, i: usize) -> usize {
        if self.condensed {
            self.h
                .landmarks
                .partition_point(|&j| j < i)
                .min(self.len().saturating_sub(1))
        } else {
            i
        }
    }
    fn skipped(&self, slot: usize) -> usize {
        if slot == 0 {
            0
        } else {
            self.at(slot) - self.at(slot - 1) - 1
        }
    }
}

/// Animate a small, contiguous insertion or removal. Never tween scroll
/// offsets or pair unrelated commits after a reorder or a large jump.
#[derive(Default)]
pub(super) struct Layout {
    visible: Vec<(usize, Id)>,
    len: usize,
    edit: Option<Edit>,
}

struct Edit {
    at: usize,
    delta: isize,
    start: f64,
}

impl Layout {
    fn contains(&self, id: &str) -> bool {
        let key = Id::new(id);
        self.visible.iter().any(|&(_, k)| k == key)
    }

    fn begin(&mut self, ui: &Ui, view: &View<'_>) -> f32 {
        let now = ui.input(|i| i.time);
        let len = view.len();
        if self.len != len {
            let delta = len as isize - self.len as isize;
            self.edit = None;
            if delta.unsigned_abs() <= 3 {
                let key =
                    |slot: usize| (slot < len).then(|| Id::new(&view.h.rows[view.at(slot)].id));
                if let Some(&(at, _)) = self.visible.iter().find(|&&(s, k)| key(s) != Some(k)) {
                    let matched = self
                        .visible
                        .iter()
                        .filter(|(s, _)| *s >= at + (-delta).max(0) as usize)
                        .all(|&(s, k)| key(s.saturating_add_signed(delta)) == Some(k));
                    if matched {
                        self.edit = Some(Edit {
                            at,
                            delta,
                            start: now,
                        });
                    }
                }
            }
            self.len = len;
        }
        self.visible.clear();
        let duration = ui.style().animation_time;
        if let Some(edit) = &self.edit {
            let elapsed = (now - edit.start) as f32;
            if elapsed < duration {
                ui.ctx().request_repaint();
                return emath::easing::cubic_out(elapsed / duration);
            }
            self.edit = None;
        }
        1.
    }

    fn row(&self, slot: usize, r: Rect, progress: f32) -> Rect {
        let Some(change) = &self.edit else {
            return r;
        };
        if slot < change.at {
            return r;
        }
        let delta = change.delta;
        let shift =
            |i: usize| HEIGHT * (1. - progress) * delta.min((i - change.at) as isize) as f32;
        Rect::from_min_max(
            r.min - vec2(0., shift(slot)),
            r.max - vec2(0., shift(slot + 1)),
        )
    }
}

fn display_modes(ui: &Ui, r: Rect, condensed: bool) -> Option<bool> {
    let mut choice = None;
    fill(ui, r, 8., SIDE);
    for (i, (label, help)) in [
        (
            "Commits",
            tr!("All loaded commits, newest first", "Tous les commits chargés, du plus récent au plus ancien"),
        ),
        (
            tr!("Key points", "Repères"),
            tr!("Show branch tips, merges and forks. Group other commits.", "Garder les branches, les fusions et les bifurcations. Regrouper les autres commits."),
        ),
    ]
    .iter()
    .enumerate()
    {
        let w = (r.width() - 6.) * 0.5;
        let item = rect(
            r.left() + 3. + w * i as f32,
            r.top() + 3.,
            w,
            r.height() - 6.,
        );
        let resp = hit(ui, item, ("mode", i)).on_hover_text(*help);
        let on = (i == 1) == condensed;
        if resp.clicked() && !on {
            choice = Some(i == 1);
        }
        if on || resp.hovered() {
            fill(ui, item, 5., if on { RAISED } else { PANEL });
        }
        center(ui, item.center(), label, 13., if on { TEXT } else { DIM });
    }
    choice
}

fn plural(n: usize, label: &str) -> String {
    format!("{n} {label}{}", if n > 1 { "s" } else { "" })
}

impl App {
    pub(super) fn commit_list(&mut self, ui: &mut Ui, r: Rect, repo: &Repo) {
        let graph = self.page == Page::Graph;
        let e = &mut self.explorer;
        if let Some(worker) = &mut e.lines {
            worker.receive(&mut e.data);
        }
        let h = &e.data;
        let n = h.rows.len();
        let has_more = h.has_more();
        let can_fold = graph && n > h.landmarks.len();
        let mut compact = can_fold
            && e.summary.unwrap_or_else(|| {
                n > 24
                    && if h.linear() {
                        (h.ref_order.len() >= 3 && h.landmarks.len() > 2)
                            || (h.ref_order.len() >= 2
                                && h.landmarks
                                    .iter()
                                    .any(|&i| i >= 13 && !h.rows[i].labels.is_empty()))
                    } else {
                        (h.merges > 0 || h.forks > 0)
                            && !h.rows.iter().take(13).any(|r| {
                                r.parents.len() > 1 || r.children.len() > 1 || r.column > 0
                            })
                    }
            });
        if !graph {
            separator(ui, r.left_top(), r.right_top());
        }
        let header = rect(r.left() + 1., r.top() + 1., r.width() - 2., 51.);
        let foot = rect(r.left() + 1., r.bottom() - 40., r.width() - 2., 39.);
        let mut x = header.left() + 11.;
        let mid = header.center().y;
        let mut anchor = None;
        if graph {
            let switch = rect(
                x,
                mid - 16.5,
                if header.width() > 600. { 174. } else { 151. },
                33.,
            );
            if let Some(summary) = display_modes(ui, switch, compact) {
                if summary && !can_fold {
                    self.note(
                        tr!(
                            "All loaded commits are already key points.",
                            "Tous les commits chargés sont déjà des repères."
                        )
                        .into(),
                    );
                    return;
                }
                e.summary = Some(summary);
                compact = summary;
                anchor = Some(e.first_visible.min(n.saturating_sub(1)));
                if summary {
                    e.find = Default::default();
                }
            }
            x = switch.right() + 11.;
        }
        let reload =
            Rect::from_center_size(header.right_center() - vec2(26., 0.), Vec2::splat(31.));
        if e.loading {
            ui.put(reload, Spinner::new().size(16.).color(ACCENT));
        } else if tool(
            ui,
            reload,
            "refresh-log",
            ic::ARROW_CLOCKWISE,
            tr!("Reload commits", "Recharger les commits"),
            MUTED,
        ) {
            self.refresh_history(repo);
            return;
        }
        if n > 0 {
            let mut right = reload.left() - 8.;
            if !graph && let Some(base) = &h.base {
                let w = (right - x - 176.).clamp(0., 342.);
                if w >= 128. {
                    let area = rect(right - w, mid - 15., w, 30.);
                    right = area.left() - 10.;
                    let loaded = h.commits.contains_key(&base.oid);
                    if base_link(ui, area, base, loaded, has_more && !e.loading) {
                        e.jump_to = Some(base.oid.clone());
                        if !loaded {
                            e.depth = e.depth.saturating_add(if repo.on_pc() { 256 } else { 80 });
                            self.fetch_history(repo, true);
                            return;
                        }
                    }
                }
            }
            let width = (right - x).min(342.);
            let field = rect(x, mid - 16., width, 32.);
            let was = !e.find.text.is_empty();
            let found = e.find.locate(ui, field, h);
            if was && e.find.text.is_empty() || !e.find.text.is_empty() && e.find.matches.is_empty()
            {
                e.highlight = None;
            }
            if let Some(i) = found {
                e.jump_to = Some(h.rows[i].id.clone());
                e.trace_tip = None;
            }
        }
        rule(ui, header.left_bottom(), header.right_bottom());
        rule(ui, foot.left_top(), foot.right_top());
        if let Some(id) = e.jump_to.as_ref()
            && let Some(i) = h.row_index(id)
        {
            if compact && h.landmarks.binary_search(&i).is_err() {
                compact = false;
                e.summary = Some(false);
                anchor = Some(i);
            } else if !e.layout.contains(id) {
                anchor = Some(i);
            }
            e.highlight = e.jump_to.take();
        }
        let view = View {
            h,
            condensed: compact,
        };
        let more = rect(foot.right() - 145., foot.top() + 5., 135., 29.);
        if let Some(id) = legend(ui, foot, &view, e, has_more) {
            e.trace_tip = None;
            e.jump_to = Some(id);
            ui.ctx().request_repaint();
        }
        if has_more
            && !e.loading
            && button(
                ui,
                more,
                "load-more",
                tr!("Load more", "Charger plus"),
                ic::PLUS,
                false,
            )
        {
            e.depth = e.depth.saturating_add(if repo.on_pc() { 256 } else { 80 });
            self.fetch_history(repo, true);
            return;
        }
        let mut list = Rect::from_min_max(
            header.left_bottom() + vec2(0., 1.),
            foot.right_top() - vec2(0., 1.),
        );
        if n == 0 {
            let (symbol, title, info) = if e.loading {
                (
                    ic::GIT_COMMIT,
                    tr!("Loading history…", "Lecture de l’historique…"),
                    "",
                )
            } else if h.tips.is_empty() {
                (
                    ic::GIT_COMMIT,
                    tr!("No commits", "Aucun commit"),
                    tr!("This repository is empty.", "Le dépôt est vide."),
                )
            } else if h.active() == 0 {
                (
                    ic::EYE,
                    tr!("No visible branches", "Aucune branche visible"),
                    tr!(
                        "Select a branch in the list.",
                        "Coche une branche dans la liste."
                    ),
                )
            } else {
                (
                    ic::CLOUD_SLASH,
                    tr!("History unavailable", "Historique indisponible"),
                    tr!(
                        "Try again or check your connection.",
                        "Réessaie ou vérifie la connexion."
                    ),
                )
            };
            e.layout = Layout::default();
            empty(ui, list, symbol, title, info);
            return;
        }
        let grid = Grid::new(h.rails.len(), list.width(), compact);
        let meta = Columns::new(
            grid.width,
            list.width(),
            compact,
            h.ref_order.len(),
            graph,
            e.trace.start,
        );
        if list.height() > 230. && !grid.wide() {
            let titles = rect(list.left(), list.top(), list.width(), 29.);
            meta.header(ui, titles);
            list.min.y += 30.;
        }
        let top = e.restore_top.as_deref().and_then(|oid| h.row_index(oid));
        if top.is_some() || !e.loading || anchor.is_some() {
            e.restore_top = None;
        }
        let mut offset = anchor
            .map(|i| (view.slot(i) as f32 * HEIGHT - HEIGHT * 2.).max(0.))
            .or_else(|| top.map(|i| view.slot(i) as f32 * HEIGHT));
        // Keep focus local to the list. Editing either filter, or navigating
        // a modal, must not also move the selected commit.
        if !ui.ctx().wants_keyboard_input()
            && !e.branch_menu
            && e.inspector.is_none()
            && self.dialog.is_none()
            && self.failed_job.is_none()
            && !self.confirm_exit
            && let Some(key) = ui.input(|s| {
                s.modifiers
                    .is_none()
                    .then(|| {
                        [
                            Key::ArrowDown,
                            Key::ArrowUp,
                            Key::Home,
                            Key::End,
                            Key::Enter,
                        ]
                        .into_iter()
                        .find(|&k| s.key_pressed(k))
                    })
                    .flatten()
            })
        {
            let first = view.slot(e.first_visible).min(view.len() - 1);
            let page = ((list.height() / HEIGHT).floor() as usize).max(1);
            let current = e
                .highlight
                .as_ref()
                .and_then(|oid| h.row_index(oid))
                .map(|i| view.slot(i));
            let slot = match key {
                Key::Home => 0,
                Key::End => view.len() - 1,
                Key::ArrowDown => current.map_or(first, |k| (k + 1).min(view.len() - 1)),
                Key::ArrowUp => current.map_or(first, |k| k.saturating_sub(1)),
                _ => current.unwrap_or(first),
            };
            if key == Key::Enter {
                if current.is_some() {
                    e.inspector = e.highlight.clone();
                }
            } else {
                e.highlight = Some(h.rows[view.at(slot)].id.clone());
                if slot < first {
                    offset = Some(slot as f32 * HEIGHT);
                } else if slot >= first + page {
                    offset = Some((slot + 1 - page) as f32 * HEIGHT);
                }
            }
        }
        let mut clicked = None;
        let mut history = None;
        let mut unroll = None;
        let mut positions = Vec::with_capacity((list.height() / HEIGHT).max(0.) as usize + 4);
        let mut hovered = None;
        let mut first = None;
        let id = ("commits", &self.selection, e.revision, compact, graph);
        let progress = e.layout.begin(ui, &view);
        log_rows(
            ui,
            list,
            id,
            view.len(),
            grid.min_width,
            offset,
            |ui, slot, row| {
                let i = view.at(slot);
                let line = &h.rows[i];
                let skip = view.skipped(slot);
                if row.bottom() > list.top() && row.top() < list.bottom() {
                    first.get_or_insert(i);
                }
                if row.top() >= list.top() - 0.5 && row.bottom() <= list.bottom() + 0.5 {
                    e.layout.visible.push((slot, Id::new(&line.id)));
                }
                let row = e.layout.row(slot, row, progress);
                positions.push(rails::Position {
                    current: i,
                    prev: slot.checked_sub(1).map(|p| view.at(p)),
                    next: (slot + 1 < view.len()).then(|| view.at(slot + 1)),
                    bounds: row,
                });
                if row.height() < 25. {
                    return;
                }
                let hitbox = if skip > 0 {
                    Rect::from_min_max(row.min, row.max - vec2(74., 0.))
                } else {
                    row
                };
                let response = hit(ui, hitbox, ("commit", &line.id));
                if !graph
                    && let Some(tip) = &self.tracked
                    && (tip.source == Source::Pc || tip.online())
                    && let Some(viewed) = inbox::Viewed::commit(
                        repo,
                        self.copy,
                        tip.source == Source::Pc,
                        &tip.name,
                        &line.id,
                    )
                {
                    self.inbox.observe(ui, row, viewed, response.clicked());
                }
                let selected = e.highlight.as_ref() == Some(&line.id);
                let over = response.hovered();
                if selected || over {
                    let col = palette(e.trace.marker(i, line));
                    fill(
                        ui,
                        row.shrink2(vec2(0., 1.)),
                        6.,
                        if selected { tint(col, BG, 0.12) } else { PANEL },
                    );
                    if selected {
                        fill(
                            ui,
                            rect(row.left(), row.top() + 6., 2., row.height() - 12.),
                            1.,
                            col,
                        );
                    }
                }
                if response.clicked() {
                    clicked = Some(line.id.clone());
                }
                if over {
                    hovered = Some(i);
                    response.on_hover_text(tooltip(h, i));
                }
                let columns = if grid.wide() {
                    Columns::new(
                        grid.width,
                        row.width(),
                        compact,
                        h.ref_order.len(),
                        graph,
                        e.trace.start,
                    )
                } else {
                    meta
                };
                match columns.line(ui, row, h, i, skip, e.trace.contains(i)) {
                    Some(Link::Expand) => unroll = Some(view.at(slot - 1) + 1),
                    Some(Link::History(j)) => history = Some(h.tips[j].clone()),
                    None => {}
                }
            },
        );
        if let Some(copy) = repo.copies.get(self.copy) {
            let ids = e
                .inspector
                .iter()
                .chain(positions.iter().map(|pos| &h.rows[pos.current].id));
            lines::Worker::request(
                &mut e.lines,
                ui.ctx(),
                &copy.path,
                ids.filter_map(|id| h.commits.get(id)),
            );
        }
        if let Some(i) = first {
            e.first_visible = i;
        }
        let focused = hovered.or_else(|| e.highlight.as_deref().and_then(|id| h.row_index(id)));
        e.motion
            .paint(ui, (list, grid), h, &positions, focused, &e.trace);
        if let Some(i) = unroll {
            ui.ctx().request_repaint();
            e.summary = Some(false);
            e.jump_to = Some(h.rows[i].id.clone());
        }
        if let Some(tip) = history {
            self.remember_graph();
            self.enter_history(repo, tip);
        } else if let Some(id) = clicked {
            e.inspector = Some(id);
        }
    }
}

fn log_rows(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash,
    count: usize,
    min_width: f32,
    offset: Option<f32>,
    mut draw: impl FnMut(&mut Ui, usize, Rect),
) {
    if min_width <= r.width() {
        scroll_rows(ui, r, id, HEIGHT, count, offset, draw);
        return;
    }
    let mut inner = ui.new_child(UiBuilder::new().max_rect(r).id_salt(id));
    inner.set_clip_rect(r.intersect(ui.clip_rect()));
    let mut list = ScrollArea::both();
    if let Some(y) = offset {
        list = list.vertical_scroll_offset(y);
    }
    list.id_salt("wide").auto_shrink([false, false]).show_rows(
        &mut inner,
        HEIGHT,
        count,
        |ui, range| {
            for i in range {
                let (row, _) = ui.allocate_exact_size(vec2(min_width, HEIGHT), Sense::hover());
                draw(ui, i, row);
            }
        },
    );
}

fn tooltip(h: &History, i: usize) -> String {
    let line = &h.rows[i];
    let c = &h.commits[&line.id];
    let mut parts = vec![
        c.title.clone(),
        lines::description(c.lines),
        format!("{}   {}", c.author, c.id),
    ];
    for &i in line.labels.iter().take(6) {
        let t = &h.tips[i];
        parts.push(format!("{}   {}", t.label(), source_text(t.source)));
    }
    if h.ref_order.len() <= 64 && line.membership.count_ones() > 1 {
        let tips = h.containing_tips(i);
        let names = tips
            .iter()
            .take(5)
            .map(|&j| h.tips[j].label())
            .collect::<Vec<_>>();
        let extra = if tips.len() > names.len() {
            tr!(
                " …\nClick to see the full list.",
                " …\nClique pour voir la liste complète."
            )
        } else {
            ""
        };
        parts.push(tr_format!(
            "In {} refs  {}{extra}",
            "Présent dans {} références  {}{extra}",
            tips.len(),
            names.join(", ")
        ));
    }
    if c.parents.len() > 1 {
        parts.push(tr_format!(
            "Merge with {} parents",
            "Fusion de {} parents",
            c.parents.len()
        ));
    }
    if line.children.len() > 1 {
        parts.push(tr_format!(
            "Common ancestor of {} paths",
            "Ancêtre commun de {} chemins",
            line.children.len()
        ));
    }
    for p in &c.parents {
        parts.push(format!(
            "↓ {}  {}",
            short(p),
            h.commits.get(p).map_or(
                tr!("outside the loaded range", "hors de la partie chargée"),
                |c| c.title.as_str()
            )
        ));
    }
    parts.join("\n")
}

#[derive(Clone, Copy)]
struct Columns {
    graph: f32,
    author: f32,
    age: f32,
    summary: bool,
    sha: bool,
    membership: bool,
    links: bool,
    preferred: Option<usize>,
}
impl Columns {
    fn new(
        graph: f32,
        width: f32,
        summary: bool,
        tips: usize,
        links: bool,
        preferred: Option<usize>,
    ) -> Self {
        let text = width - graph - lines::WIDTH;
        let membership = summary && (2..=64).contains(&tips);
        Self {
            graph,
            membership,
            links,
            preferred,
            author: if membership && text > 377. {
                if text > 610. { 102. } else { 91. }
            } else if text > 560. {
                (text * 0.155).clamp(94., 144.)
            } else {
                0.
            },
            age: if text > if membership { 560. } else { 440. } {
                92.
            } else {
                0.
            },
            sha: text > 760.,
            summary,
        }
    }
    fn right(&self, r: Rect) -> f32 {
        r.right() - if self.sha || self.summary { 78. } else { 18. }
    }
    fn header(&self, ui: &Ui, r: Rect) {
        let y = r.center().y;
        let tail = self.right(r);
        let end = tail - lines::WIDTH;
        center(ui, pos2(end + 44., y), "LOC", 12., DIM);
        icon(ui, pos2(r.left() + 22., y), ic::GIT_BRANCH, 15., DIM);
        txt(ui, pos2(r.left() + self.graph, y), "Commit", 12.5, DIM);
        if self.author > 0. {
            txt(
                ui,
                pos2(end - self.age - self.author, y),
                if self.membership {
                    "Branches"
                } else {
                    tr!("Author", "Auteur")
                },
                12.5,
                DIM,
            );
        }
        if self.age > 0. {
            txt(ui, pos2(end - self.age, y), "Date", 12.5, DIM);
        }
        if self.summary || self.sha {
            txt(
                ui,
                pos2(tail, y),
                if self.summary {
                    tr!("Hidden", "Masqués")
                } else {
                    "SHA"
                },
                12.5,
                DIM,
            );
        }
        separator(ui, r.left_bottom(), r.right_bottom());
    }
    fn line(
        &self,
        ui: &Ui,
        r: Rect,
        h: &History,
        i: usize,
        skip: usize,
        lit: bool,
    ) -> Option<Link> {
        let row = &h.rows[i];
        let c = &h.commits[&row.id];
        let tail = self.right(r);
        let end = tail - lines::WIDTH;
        let y = r.center().y;
        lines::paint(ui, pos2(end + 44., y), c.lines, lit);
        let mut x = r.left() + self.graph;
        let mut stop = end - self.age - self.author - 13.;
        if stop - x < 195. && !row.labels.is_empty() || stop - x < 287. && row.labels.len() > 1 {
            stop = end - 7.;
        }
        let muted = if lit { MUTED } else { DIM };
        if self.author > 0. && stop < end - self.age - self.author {
            let p = pos2(end - self.age - self.author, y);
            if self.membership {
                coverage(ui, p, self.author - 14., h, row, lit);
            } else {
                clip(ui, p, self.author - 14., &c.author, 12.7, muted, false);
            }
        }
        if self.age > 0. && stop < end - self.age {
            clip(
                ui,
                pos2(end - self.age, y),
                self.age - 8.,
                &age(c.at),
                12.4,
                DIM,
                false,
            );
        }
        if self.sha && !self.summary {
            ui.painter().text(
                pos2(tail, y),
                Align2::LEFT_CENTER,
                short(&c.id),
                FontId::monospace(12.4),
                muted,
            );
        }
        let mut link = None;
        if skip > 0 {
            let b = rect(tail - 6., y - 11., 61., 22.);
            let more = hit(ui, b, ("expand", i)).on_hover_text(tr_format!(
                "Show {} between these key points",
                "Afficher {} entre les deux repères",
                plural(skip, "commit")
            ));
            fill(ui, b, 5., if more.hovered() { TINT } else { PANEL });
            center(ui, b.center(), &format!("+{skip}"), 12., ACCENT);
            if more.clicked() {
                link = Some(Link::Expand);
            }
        }
        if !self.links && h.base.as_ref().is_some_and(|base| base.oid == row.id) {
            let tag = rect(x, y - 11., 62., 22.);
            fill(ui, tag, 6., TINT);
            icon(
                ui,
                tag.left_center() + vec2(12., 0.),
                ic::GIT_FORK,
                14.,
                ACCENT,
            );
            bold(ui, tag.left_center() + vec2(24., 0.), "Base", 12., ACCENT);
            x += 69.;
        }
        let merge = c.parents.len() > 1;
        let available = stop - x;
        let cap = if row.labels.len() > 1 {
            (available * 0.68).min(available - 90.).max(125.)
        } else {
            available * 0.56
        };
        if !row.labels.is_empty() {
            let (after, tag) = labels(ui, h, row, pos2(x, y), cap, lit, self);
            x = after;
            if let Some(j) = tag {
                link = Some(Link::History(j));
            }
        }
        if merge && stop - x > 70. {
            icon(
                ui,
                pos2(x + 8., y),
                ic::GIT_MERGE,
                16.,
                if lit { palette(row.color) } else { DIM },
            );
            x += 22.;
        }
        clip(
            ui,
            pos2(x, y),
            stop - x,
            &c.title,
            14.,
            if lit { TEXT } else { DIM },
            false,
        );
        link
    }
}

fn base_link(
    ui: &Ui,
    r: Rect,
    base: &gitluneo::history::base::Base,
    loaded: bool,
    more: bool,
) -> bool {
    let resp = if loaded || more {
        hit(ui, r, "branch-base")
    } else {
        ui.interact(r, ui.id().with("branch-base"), Sense::hover())
    }
    .on_hover_ui(|ui| {
        let action = if loaded {
            tr!("Jump to the shared commit", "Aller au commit commun")
        } else if more {
            tr!(
                "Load the next page to find this commit",
                "Charger la page suivante pour retrouver ce commit"
            )
        } else {
            tr!("Outside the loaded history", "Hors de l’historique chargé")
        };
        let mut help = format!(
            "{}   {}\n{}\n{}",
            tr!("Common base with", "Base commune avec"),
            base.reference,
            base.oid,
            action
        );
        help.push_str(tr!(
            "\nInferred from current history. Merges or rebases can change the result.",
            "\nDéduite de l’historique actuel. Une fusion ou un rebase peut la modifier."
        ));
        if base.tied {
            help.push_str(tr!(
                "\nSeveral branches are equally close.",
                "\nPlusieurs branches sont aussi proches."
            ));
        }
        if base.limited {
            help.push_str(tr!(
                "\nOnly some branches could be compared.",
                "\nSeule une partie des branches a été comparée."
            ));
        }
        ui.label(help);
    });
    fill(ui, r, 7., if resp.hovered() { TINT } else { PANEL });
    let y = r.center().y;
    icon(ui, pos2(r.left() + 15., y), ic::GIT_FORK, 15., ACCENT);
    let mut x = r.left() + 29.;
    if r.width() > 258. {
        x = ui
            .painter()
            .text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                tr!("Common base", "Base commune"),
                font(12.5, false),
                MUTED,
            )
            .right()
            + 9.;
    }
    let sha = ui.painter().text(
        pos2(r.right() - 10., y),
        Align2::RIGHT_CENTER,
        short(&base.oid),
        FontId::monospace(12.5),
        ACCENT,
    );
    clip(
        ui,
        pos2(x, y),
        sha.left() - x - 8.,
        &base.reference,
        13.,
        TEXT,
        true,
    );
    resp.clicked()
}

fn labels(
    ui: &Ui,
    h: &History,
    row: &Row,
    origin: Pos2,
    max: f32,
    lit: bool,
    columns: &Columns,
) -> (f32, Option<usize>) {
    let mut x = origin.x;
    let mut open = None;
    // When several aliases share a dot, always show the reference being
    // followed, even if it would otherwise be hidden inside "+N".
    let pinned = columns
        .preferred
        .filter(|i| row.labels.iter().skip(2).any(|j| j == i));
    let order = pinned
        .into_iter()
        .chain(row.labels.iter().copied().filter(|&j| Some(j) != pinned));
    for (idx, i) in order.enumerate() {
        let t = &h.tips[i];
        let col = if lit { palette(row.marker()) } else { DIM };
        let label = t.label();
        let wanted = ui
            .painter()
            .layout_no_wrap(label.clone(), font(12.6, false), TEXT)
            .size()
            .x
            + 33.;
        let left = origin.x + max - x;
        // Give the local name and its origin counterpart space on the
        // same commit. Long names can be read in full on hover.
        let pair = row.labels.len() >= 2 && max >= 160.;
        let reserve = if pair && idx == 0 {
            (max * 0.52).min(202.) + if row.labels.len() > 2 { 26. } else { 5. }
        } else if idx + 1 < row.labels.len() {
            29.
        } else {
            0.
        };
        if idx > 0 && wanted + reserve > left && !(pair && idx == 1 && left >= 76.) {
            bold(
                ui,
                pos2(x, origin.y),
                &format!("+{}", row.labels.len() - idx),
                12.,
                MUTED,
            );
            x += 30.;
            break;
        }
        let width = wanted.min((left - reserve).clamp(58., 238.));
        let tag = rect(x, origin.y - 11.5, width, 23.);
        let mut strength = 0.108;
        if columns.links {
            let response = hit(ui, tag, ("see-tip", i)).on_hover_text(tr_format!(
                "{}   {}\nOpen history for this branch",
                "{}   {}\nOuvrir l’historique de cette branche",
                label,
                source_text(t.source)
            ));
            if response.hovered() {
                strength = 0.29;
            }
            if response.clicked() {
                open = Some(i);
            }
        }
        fill(ui, tag, 6., tint(col, BG, strength));
        if columns.preferred == Some(i) {
            ui.painter()
                .rect_stroke(tag, 5., Stroke::new(1.0_f32, col), StrokeKind::Inside);
        }
        icon(
            ui,
            tag.left_center() + vec2(12., 0.),
            glyph(t.source),
            13.5,
            col,
        );
        clip(
            ui,
            tag.left_center() + vec2(24., 0.),
            width - 28.,
            &label,
            12.6,
            col,
            false,
        );
        x += width + 7.;
    }
    (x, open)
}

// Preserve individual colors for small selections. With many references,
// show coverage instead of squeezing dozens of colored marks together.
fn coverage(ui: &Ui, p: Pos2, w: f32, h: &History, r: &Row, lit: bool) {
    let n = h.ref_order.len();
    let count = r.membership.count_ones();
    let muted = if lit { TEXT } else { DIM };
    if n == 0 {
        return;
    }
    if n > 8 {
        let width = (w - 32.).max(4.);
        fill(ui, rect(p.x + 23., p.y - 2., width, 4.), 2., LINE);
        let fraction = count as f32 / n as f32;
        let progress = if lit {
            tint(ACCENT, DIM, fraction)
        } else {
            DIM
        };
        fill(
            ui,
            rect(p.x + 23., p.y - 2., width * fraction, 4.),
            2.,
            progress,
        );
        ui.painter().text(
            p + vec2(16., 0.),
            Align2::RIGHT_CENTER,
            count.to_string(),
            font(12.5, false),
            muted,
        );
        return;
    }
    let step = ((w - 22.) / n as f32).min(9.);
    ui.painter().text(
        p + vec2(16., 0.),
        Align2::RIGHT_CENTER,
        count.to_string(),
        font(12.4, true),
        muted,
    );
    for (j, &idx) in h.ref_order.iter().enumerate() {
        let x = p.x + 24. + step * j as f32;
        let present = (r.membership & (1u64 << j)) != 0;
        let c = if !present {
            LINE
        } else if lit {
            tip_color(h, idx)
        } else {
            DIM
        };
        let height = if present { 13. } else { 6. };
        fill(
            ui,
            rect(x, p.y - height * 0.5, (step - 1.6).min(5.5), height),
            1.6,
            c,
        );
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Junction {
    Merge,
    Fork,
}
impl Junction {
    fn seek(self, h: &History, start: usize, prev: bool) -> Option<usize> {
        let n = h.rows.len();
        (0..n)
            .map(|d| {
                if prev {
                    (start + n - d) % n
                } else {
                    (start + d) % n
                }
            })
            .find(|&i| {
                let row = &h.rows[i];
                match self {
                    Self::Merge => h.commits[&row.id].parents.len() > 1,
                    Self::Fork => row.children.len() > 1,
                }
            })
    }
}

/// The counts double as shortcuts, so even a junction far below the fold
/// can be reached without adding a separate toolbar.
fn legend(ui: &Ui, r: Rect, view: &View<'_>, e: &Explorer, has_more: bool) -> Option<String> {
    let h = view.h;
    let n = h.rows.len();
    let y = r.center().y;
    let mut x = r.left() + 14.;
    let right = r.right() - if has_more { 149. } else { 12. };
    let count = plural(n, "commit");
    let details = if view.condensed && right - x > 395. {
        format!(
            "{}   {count}",
            plural(view.len(), tr!("key point", "repère"))
        )
    } else {
        count
    };
    let label = ui.painter().text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        details,
        font(12.5, false),
        MUTED,
    );
    x = label.right() + 15.;
    if n == 0 || e.loading || h.forks + h.merges == 0 {
        let (info, help) = if e.loading {
            (
                tr!("Loading…", "Chargement…"),
                tr!(
                    "Loading the remaining branches.",
                    "Les autres branches sont en cours de chargement."
                ),
            )
        } else if n == 0 {
            ("", "")
        } else if h.linear() && !h.incomplete {
            (
                tr!("Linear history", "Historique linéaire"),
                tr!(
                    "The loaded commits form a single line. Labels show where the branches point.",
                    "Les commits chargés forment une seule chaîne. Les étiquettes indiquent la position des branches."
                ),
            )
        } else if h.incomplete {
            (
                tr!("Partial history", "Historique partiel"),
                if has_more {
                    tr!(
                        "Load more commits to find the missing parents.",
                        "Charge la suite pour retrouver les parents manquants."
                    )
                } else {
                    tr!(
                        "Some parent commits are missing from the available data.",
                        "Certains parents sont absents des données disponibles."
                    )
                },
            )
        } else {
            (
                tr!("Unrelated histories", "Histoires indépendantes"),
                tr!(
                    "These branches have no common ancestor in the visible graph.",
                    "Ces branches n’ont pas d’ancêtre commun dans le graphe affiché."
                ),
            )
        };
        if !info.is_empty() && right > x + 30. {
            icon(ui, pos2(x + 6., y), ic::INFO, 14., DIM);
            clip(
                ui,
                pos2(x + 18., y),
                right - x - 18.,
                info,
                12.5,
                MUTED,
                false,
            );
            ui.interact(
                rect(x, r.top(), right - x, r.height()),
                Id::new("log-info"),
                Sense::hover(),
            )
            .on_hover_text(help);
        }
        return None;
    }
    for (kind, num, name, icon_name, help) in [
        (
            Junction::Merge,
            h.merges,
            tr!("merge", "fusion"),
            ic::GIT_MERGE,
            tr!(
                "A merge has multiple parents, drawn below the double ring.",
                "Une fusion a plusieurs parents, dessinés sous le double anneau."
            ),
        ),
        (
            Junction::Fork,
            h.forks,
            tr!("fork", "bifurcation"),
            ic::GIT_FORK,
            tr!(
                "A fork is a commit with multiple paths leading up from it.",
                "Une bifurcation est un commit dont partent plusieurs chemins vers le haut."
            ),
        ),
    ] {
        if num == 0 {
            continue;
        }
        let label = plural(num, name);
        let width = ui
            .painter()
            .layout_no_wrap(label.clone(), font(12.5, true), TEXT)
            .size()
            .x
            + 36.;
        let small = x + width > right
            || (kind == Junction::Merge && h.forks > 0 && x + width + 134. > right);
        let w = if small { 54. } else { width };
        let area = rect(x, y - 14., w, 28.);
        let resp = hit(ui, area, ("junction", name)).on_hover_text(tr_format!(
            "{label}\n{help}\nClick for next, Shift + click for previous",
            "{label}\n{help}\nClic pour la suivante, Maj + clic pour la précédente"
        ));
        if resp.hovered() {
            fill(ui, area, 6., RAISED);
        }
        let col = if resp.hovered() { TEXT } else { ACCENT };
        icon(ui, pos2(x + 12., y), icon_name, 15., col);
        let text = if small { num.to_string() } else { label };
        clip(ui, pos2(x + 25., y), w - 27., &text, 12.5, col, true);
        if resp.clicked() {
            let prev = ui.input(|s| s.modifiers.shift);
            let start = e
                .highlight
                .as_ref()
                .and_then(|oid| h.row_index(oid))
                .map_or(e.first_visible.min(n - 1), |i| {
                    if prev { (i + n - 1) % n } else { (i + 1) % n }
                });
            return kind.seek(h, start, prev).map(|i| h.rows[i].id.clone());
        }
        x += w + 4.;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folding_keeps_adjacent_commit_rows_together() {
        let mut layout = Layout {
            edit: Some(Edit {
                at: 2,
                delta: 1,
                start: 0.,
            }),
            ..Default::default()
        };
        let row = |i: usize| rect(0., i as f32 * HEIGHT, 700., HEIGHT);
        for p in [0., 0.4, 1.] {
            let inserted = layout.row(2, row(2), p);
            assert_eq!(inserted.top(), row(1).bottom());
            assert_eq!(inserted.bottom(), layout.row(3, row(3), p).top());
            assert!((inserted.height() - HEIGHT * p).abs() < 0.001);
        }
        layout.edit.as_mut().unwrap().delta = -1;
        assert_eq!(layout.row(2, row(2), 0.), row(3));
        assert_eq!(layout.row(2, row(2), 1.), row(2));
    }
}
