//! Repository selection and navigation for the multi-reference Git graph.
use super::*;

impl App {
    pub fn open_repository(&mut self, key: String) {
        let graph = matches!(self.page, Page::GraphIndex | Page::Graph);
        self.select(key);
        if graph && let Some(repo) = self.current().cloned() {
            self.show_graph(&repo, Page::GraphIndex, None);
        }
    }

    pub fn graph_index(&mut self, ui: &mut Ui, r: Rect) {
        let x = r.left();
        let y = r.top();
        bold(ui, pos2(x, y + 22.), tr!("Graph", "Graphe"), 31., TEXT);
        txt(
            ui,
            pos2(x, y + 55.),
            tr!(
                "Choose a repository to compare branches.",
                "Choisis un dépôt pour comparer ses branches."
            ),
            14.5,
            MUTED,
        );
        self.filters(ui, rect(x, y + 85., r.width(), 32.));
        self.repository_table(ui, Rect::from_min_max(pos2(x, y + 131.), r.max));
    }

    pub fn leave_graph(&mut self) {
        self.page = self.graph_origin;
        if self.page == Page::Detail
            && self.tab == Tab::History
            && let Some(repo) = self.current().cloned()
        {
            self.resume_branch(&repo);
        }
    }

    pub fn graph_header(&mut self, ui: &mut Ui, r: Rect) {
        let Some(repo) = self.current().cloned() else {
            self.page = Page::GraphIndex;
            return;
        };
        rule(ui, r.left_bottom(), r.right_bottom());
        let x = r.left() + 17.;
        let mid = r.center().y;
        let nav = rect(x, mid - 18., 104., 36.);
        let back = hit(ui, nav, "graph-index").on_hover_text(tr!(
            "Switch repository   Ctrl+K",
            "Changer de dépôt   Ctrl+K"
        ));
        surface(ui, &back, nav, false, BG);
        icon(ui, pos2(x + 15., mid), ic::ARROW_LEFT, 17., MUTED);
        txt(ui, pos2(x + 32., mid), tr!("Graph", "Graphe"), 15., MUTED);
        if back.clicked() {
            self.page = Page::GraphIndex;
            return;
        }
        icon(ui, pos2(x + 111., mid), ic::CARET_RIGHT, 14., DIM);
        let mut end = r.right() - 20.;
        if button(
            ui,
            rect(end - 146., mid - 18., 146., 36.),
            "show-repo",
            tr!("View repository", "Voir le dépôt"),
            ic::BOOK_BOOKMARK,
            false,
        ) {
            self.remember_graph();
            self.page = Page::Detail;
            self.tab = Tab::Branches;
            return;
        }
        end -= 158.;
        if repo.copies.len() > 1 {
            end -= 135.;
            if button(
                ui,
                rect(end, mid - 18., 125., 36.),
                "graph-copy",
                &tr_format!(
                    "Copy {} / {}",
                    "Copie {} / {}",
                    self.copy + 1,
                    repo.copies.len()
                ),
                ic::SWAP,
                false,
            ) {
                self.copy = (self.copy + 1) % repo.copies.len();
                self.stop_history();
                self.explorer = Default::default();
                self.tab = Tab::Branches;
                self.tracked = None;
                self.compare();
                self.show_graph(&repo, self.graph_origin, None);
                return;
            }
        }
        let title = rect(x + 127., mid - 21., (end - x - 135.).max(40.), 42.);
        let res = hit(ui, title, "choose-graph").on_hover_text(tr_format!(
            "{}\nSwitch repository   Ctrl+K",
            "{}\nChanger de dépôt   Ctrl+K",
            repo.full()
        ));
        let full = repo.full();
        let width = ui
            .painter()
            .layout_no_wrap(full.to_owned(), font(21., true), TEXT)
            .size()
            .x
            .min(title.width() - 30.);
        clip(
            ui,
            title.left_center(),
            width + 1.,
            full,
            21.,
            if res.hovered() { ACCENT } else { TEXT },
            true,
        );
        icon(
            ui,
            title.left_center() + vec2(width + 16., 2.),
            ic::CARET_DOWN,
            14.,
            MUTED,
        );
        if res.clicked() {
            self.page = Page::GraphIndex;
        }
    }

    pub fn graph_view(&mut self, ui: &mut Ui, r: Rect) {
        let Some(repo) = self.current().cloned() else {
            self.page = Page::GraphIndex;
            return;
        };
        if self.explorer.depth == 0 {
            self.show_graph(&repo, self.graph_origin, None);
        }
        self.timeline(ui, r, &repo);
    }
}
