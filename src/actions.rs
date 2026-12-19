use super::*;
use gitluneo::{
    editor::{self, Editor},
    ops::{Action, Head, Plan},
};

enum Stage {
    Menu,
    Review(Action),
    Ide,
}
pub struct Dialog {
    repo: Repo,
    copy: usize,
    branch: Branch,
    stage: Stage,
    typed: String,
    prefer_remote: bool,
}
enum Job {
    Run(Plan),
    Open(Editor, PathBuf, Option<Plan>),
    Clone(Editor, String, Head),
}

pub fn dialog(id: &str) -> Modal {
    let key = Id::new(id);
    Modal::new(key)
        .area(Modal::default_area(key).fade_in(false))
        .frame(dialog_frame())
}
fn tile(ui: &mut Ui, glyph: &str, label: &str, detail: &str, color: C, enabled: bool) -> bool {
    let height = if ui.ctx().screen_rect().height() < 700. {
        49.
    } else {
        56.
    };
    let (b, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let active = enabled && response.hovered();
    if enabled {
        surface(ui, &response, b, false, BG);
    }
    separator(
        ui,
        b.left_bottom() + vec2(48., 0.),
        b.right_bottom() - vec2(12., 0.),
    );
    let p = b.left_center();
    icon(
        ui,
        p + vec2(25., 0.),
        glyph,
        22.,
        if enabled { color } else { DIM },
    );
    clip(
        ui,
        p + vec2(50., -10.),
        b.width() - 86.,
        label,
        14.5,
        if enabled { TEXT } else { DIM },
        true,
    );
    clip(
        ui,
        p + vec2(50., 10.),
        b.width() - 80.,
        detail,
        12.5,
        if enabled { MUTED } else { DIM },
        false,
    );
    if enabled {
        icon(
            ui,
            b.right_center() - vec2(20., 0.),
            ic::CARET_RIGHT,
            14.,
            if active { TEXT } else { DIM },
        );
        return response.on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    false
}
pub fn dialog_frame() -> Frame {
    Frame::new()
        .inner_margin(21.)
        .corner_radius(15.)
        .fill(BG)
        .stroke(Stroke::new(1_f32, LINE))
}
fn caption(ui: &mut Ui, label: &str, text: &str, color: C) {
    let (b, res) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
    txt(ui, b.left_center(), label, 13., MUTED);
    clip(
        ui,
        b.left_center() + vec2(102., 0.),
        b.width() - 105.,
        text,
        14.,
        color,
        true,
    );
    res.on_hover_text(text);
}
impl App {
    pub fn manage(&mut self, repo: &Repo, branch: &Branch) {
        if self.running.is_some() {
            self.note(
                tr!(
                    "An operation is already in progress.",
                    "Une opération est déjà en cours."
                )
                .into(),
            );
            return;
        }
        self.dialog = Some(Dialog {
            repo: repo.clone(),
            copy: self.copy,
            branch: branch.clone(),
            stage: Stage::Menu,
            typed: String::new(),
            prefer_remote: self.page == Page::Detail
                && self.tab == Tab::History
                && !self.tracks_local(),
        });
    }
    pub fn ide(&mut self, repo: &Repo, requested: Option<(&str, bool)>) {
        let branches = repo.branches(self.copy);
        let b = requested
            .and_then(|(name, _)| branches.iter().find(|b| b.name == name))
            .or_else(|| branches.first())
            .cloned()
            .unwrap_or(Branch {
                name: String::new(),
                local: None,
                remote: None,
                tracking: None,
                state: State::Unconfirmed,
            });
        self.manage(repo, &b);
        if let Some(d) = &mut self.dialog {
            d.stage = Stage::Ide;
            d.prefer_remote = requested.is_some_and(|(_, remote)| remote);
        }
    }
    fn run_job(&mut self, job: Job) {
        if self.running.is_some() {
            return;
        }
        let (label, online) = match &job {
            Job::Run(p) => (p.action.verb().to_owned(), p.action.remote()),
            Job::Open(e, ..) => (
                tr_format!("Opening in {}", "Ouverture dans {}", e.label()),
                false,
            ),
            Job::Clone(e, ..) => (
                tr_format!("Cloning for {}", "Clonage pour {}", e.label()),
                true,
            ),
        };
        if matches!(&job,Job::Run(p) if p.action.remote()) && !self.write_enabled {
            self.note(gitluneo::auth::read_only().into());
            return;
        }
        if online && self.prefs.offline {
            self.note(
                tr!(
                    "Resume GitHub sync in Settings.",
                    "Réactive GitHub dans les réglages."
                )
                .into(),
            );
            return;
        }
        if let Job::Open(e, ..) | Job::Clone(e, ..) = &job {
            self.prefs.editor = *e;
            self.save();
        }
        // Refresh only the affected clone and/or remote after the command.
        let local = match &job {
            Job::Run(p) if !p.action.remote() => p.directory.clone(),
            Job::Open(_, path, Some(_)) => Some(path.clone()),
            _ => None,
        };
        let remote = match &job {
            Job::Run(p) if p.action.remote() => p.repo.clone(),
            _ => None,
        };
        self.running = Some(label);
        let out = self.work.port.clone();
        let account = self.prefs.account.clone();
        std::thread::spawn(move || {
            let result = (|| -> anyhow::Result<String> {
                match job {
                    Job::Run(plan) => plan.execute(&account),
                    Job::Open(e, path, switch) => {
                        if e.find().is_none() {
                            tr_bail!(
                                "{} not found. Check your PATH.",
                                "{} est introuvable. Vérifiez le PATH.",
                                e.label()
                            );
                        }
                        if let Some(plan) = switch {
                            plan.execute(&account)?;
                        }
                        e.open(&path)?;
                        Ok(tr_format!(
                            "Requested to open in {}",
                            "Ouverture demandée dans {}",
                            e.label()
                        ))
                    }
                    Job::Clone(e, full, head) => {
                        if e.find().is_none() {
                            tr_bail!(
                                "{} not found. Check your PATH.",
                                "{} est introuvable. Vérifiez le PATH.",
                                e.label()
                            );
                        }
                        let Some(parent) = rfd::FileDialog::new()
                            .set_title(tr!(
                                "Choose a parent folder for the new clone",
                                "Choisir le dossier parent du nouveau clone"
                            ))
                            .pick_folder()
                        else {
                            return Ok(tr!("Clone canceled", "Clonage annulé").into());
                        };
                        let path = editor::clone_for_editor(&account, &full, &head, &parent)?;
                        out.send(Event::Folder(path.clone()));
                        e.open(&path)?;
                        Ok(tr_format!(
                            "Cloned “{}” and opened it in {}",
                            "« {} » clonée et ouverte dans {}",
                            head.name,
                            e.label()
                        ))
                    }
                }
            })();
            out.send(Event::Operation(Outcome {
                result: result.map_err(|e| e.to_string()),
                local,
                remote,
            }));
        });
    }
    pub fn actions(&mut self, ctx: &Context) {
        if self.confirm_exit
            && let Some(job) = self.running.as_deref()
        {
            let modal = dialog("exit").show(ctx, |ui| {
                ui.set_width(425.);
                ui.spacing_mut().item_spacing = vec2(10., 15.);
                ui.heading(tr!("Operation in progress", "Opération en cours"));
                ui.label(RichText::new(job).strong().color(ACCENT));
                ui.label(tr!(
                    "The command may keep running after GitLuneo closes.",
                    "La commande peut continuer après la fermeture de GitLuneo."
                ));
                ui.horizontal(|ui| {
                    let stay = ui
                        .add_sized(
                            [204., 38.],
                            Button::new(tr!("Stay", "Rester")).fill(PRIMARY_DARK),
                        )
                        .clicked();
                    if ui
                        .add_sized(
                            [204., 38.],
                            Button::new(tr!("Quit anyway", "Quitter quand même")).fill(RAISED),
                        )
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    stay
                })
                .inner
            });
            if modal.inner || modal.should_close() {
                self.confirm_exit = false;
            }
            return;
        }
        if let Some(msg) = self.failed_job.clone() {
            let modal = dialog("problem").show(ctx, |ui| {
                ui.set_width(425.);
                ui.spacing_mut().item_spacing = vec2(10., 15.);
                ui.heading(tr!("Operation interrupted", "Opération interrompue"));
                ui.label(RichText::new(msg).size(15.).color(GOLD));
                ui.add_sized(
                    [425., 36.],
                    Button::new(tr!("Close", "Fermer")).fill(RAISED),
                )
                .clicked()
            });
            if modal.inner || modal.should_close() {
                self.failed_job = None;
            }
            return;
        }
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let old_editor = self.prefs.editor;
        let modal = dialog("operation").show(ctx, |ui| {
            d.show(
                ui,
                self.prefs.offline,
                self.write_enabled,
                &mut self.prefs.editor,
            )
        });
        if old_editor != self.prefs.editor {
            self.save();
        }
        if modal.should_close() {
            return;
        }
        match modal.inner {
            Step::Close => {}
            Step::Open(stage) => {
                d.typed.clear();
                d.stage = stage;
                self.dialog = Some(d);
            }
            Step::Stay => self.dialog = Some(d),
            Step::Submit(job) => self.run_job(job),
        }
    }
}

enum Step {
    Stay,
    Close,
    Open(Stage),
    Submit(Job),
}

// All controls use the same frozen comparison as the confirmation screen.
// The worker revalidates the captured object identifiers before any change.
struct Selection<'a> {
    repo: &'a Repo,
    branch: &'a Branch,
    local: Option<&'a Local>,
    active: Option<Head>,
    online: bool,
}
impl Dialog {
    fn show(&mut self, ui: &mut Ui, offline: bool, write: bool, editor: &mut Editor) -> Step {
        ui.set_width(454.);
        let small = ui.ctx().screen_rect().height() < 700.;
        ui.spacing_mut().item_spacing = vec2(8., if small { 6. } else { 9. });
        let (top, _) = ui.allocate_exact_size(vec2(454., 34.), Sense::hover());
        let title = match &self.stage {
            Stage::Menu => tr!("Branch actions", "Actions de branche"),
            Stage::Ide => tr!("Open in IDE", "Ouvrir dans l’IDE"),
            Stage::Review(a) => a.verb(),
        };
        bold(ui, top.left_center(), title, 21., TEXT);
        let dismiss = Rect::from_center_size(top.right_center() - vec2(15., 0.), Vec2::splat(30.));
        if tool(ui, dismiss, "dismiss", ic::X, tr!("Close", "Fermer"), MUTED) {
            return Step::Close;
        }
        caption(ui, tr!("Repository", "Dépôt"), self.repo.full(), TEXT);
        let name = &self.branch.name;
        caption(
            ui,
            tr!("Branch", "Branche"),
            if name.is_empty() { "—" } else { name },
            ACCENT,
        );
        let local = self.repo.copies.get(self.copy);
        if let Some(l) = local {
            caption(
                ui,
                tr!("Local copy", "Copie locale"),
                &l.path.display().to_string(),
                MUTED,
            );
        }
        ui.add_space(1.);
        let active = local.and_then(|l| l.heads.get(&l.branch).map(|id| Head::new(&l.branch, id)));
        let selected = Selection {
            repo: &self.repo,
            branch: &self.branch,
            local,
            active,
            online: !offline && self.repo.remote.is_some(),
        };
        match &mut self.stage {
            Stage::Menu => selected.menu(ui, write),
            Stage::Ide => selected.ide(ui, editor, self.prefer_remote),
            Stage::Review(action) => selected.review(ui, action, &mut self.typed),
        }
    }
}

impl Selection<'_> {
    fn primary(&self) -> &str {
        self.repo
            .remote
            .as_ref()
            .map(|g| g.default_branch.as_str())
            .unwrap_or_default()
    }
    fn protected(&self) -> bool {
        self.branch.name == self.primary() || matches!(self.branch.name.as_str(), "master" | "main")
    }
    fn local_tip(&self) -> Option<Head> {
        self.branch
            .local
            .as_deref()
            .map(|id| Head::new(&self.branch.name, id))
    }
    fn remote_tip(&self) -> Option<Head> {
        self.branch
            .remote
            .as_deref()
            .map(|id| Head::new(&self.branch.name, id))
    }
    fn plan(&self, source: Head, action: Action) -> Plan {
        Plan {
            source,
            action,
            directory: self.local.map(|l| l.path.clone()),
            repo: self.repo.remote.as_ref().map(|r| r.full.clone()),
            default: self.primary().to_owned(),
        }
    }
    fn menu(&self, ui: &mut Ui, write: bool) -> Step {
        let name = &self.branch.name;
        let local = self.branch.local.is_some();
        let remote = self.branch.remote.is_some();
        let cloud = self.repo.remote.as_ref();
        if tile(
            ui,
            ic::CODE,
            tr!("Open in IDE", "Ouvrir dans l’IDE"),
            tr!(
                "Cursor or Visual Studio Code",
                "Cursor ou Visual Studio Code"
            ),
            BLUE,
            true,
        ) {
            return Step::Open(Stage::Ide);
        }
        if local && cloud.is_some() {
            let synced = self.branch.state == State::Equal;
            let info = if !self.online {
                tr!("GitHub paused", "GitHub en pause")
            } else if !write {
                tr!("Read only on GitHub", "Lecture seule sur GitHub")
            } else if synced {
                tr!(
                    "Commits are already in sync",
                    "Les commits sont déjà synchronisés"
                )
            } else if !remote {
                tr!(
                    "Publish this local branch to origin",
                    "Publier cette branche locale sur origin"
                )
            } else {
                tr!(
                    "Push local commits without forcing",
                    "Envoyer les commits locaux sans forcer"
                )
            };
            if tile(
                ui,
                ic::CLOUD_ARROW_UP,
                tr!("Push to GitHub", "Push vers GitHub"),
                info,
                MINT,
                self.online && write && !synced,
            ) {
                let action = Action::Push {
                    previous: self.branch.remote.clone(),
                };
                return Step::Open(Stage::Review(action));
            }
        }
        if let Some(head) = self.active.as_ref().filter(|_| local) {
            if self.local.is_some_and(|l| l.heads.len() > 1)
                && tile(
                    ui,
                    ic::GIT_MERGE,
                    tr!("Merge locally", "Fusionner sur ce PC"),
                    tr!(
                        "Choose a local target branch",
                        "Choisir une branche locale de destination"
                    ),
                    ACCENT,
                    true,
                )
            {
                let into = if head.name != *name {
                    head.clone()
                } else {
                    Head::new("", "")
                };
                let action = Action::MergeLocal {
                    current: head.clone(),
                    into,
                };
                return Step::Open(Stage::Review(action));
            }
            if head.name != *name
                && tile(
                    ui,
                    ic::SWAP,
                    tr!("Switch to this branch", "Activer cette branche"),
                    tr!(
                        "Switch branches if the working tree is clean",
                        "Changer la branche si le dossier est propre"
                    ),
                    BLUE,
                    true,
                )
            {
                return Step::Open(Stage::Review(Action::Switch {
                    current: head.clone(),
                }));
            }
        }
        if let Some(g) = cloud.filter(|g| remote && g.heads.len() > 1) {
            let info = if !write {
                tr!("Read only on GitHub", "Lecture seule sur GitHub")
            } else if self.online {
                tr!(
                    "Choose a target branch",
                    "Choisir la branche de destination"
                )
            } else {
                tr!("GitHub paused", "GitHub en pause")
            };
            if tile(
                ui,
                ic::GITHUB_LOGO,
                tr!("Merge on GitHub", "Fusionner sur GitHub"),
                info,
                ACCENT,
                self.online && write,
            ) {
                let into = g
                    .heads
                    .get(self.primary())
                    .filter(|_| name != self.primary())
                    .map(|id| Head::new(self.primary(), id))
                    .unwrap_or_else(|| Head::new("", ""));
                return Step::Open(Stage::Review(Action::MergeGitHub { into }));
            }
        }
        let protected = self.protected();
        if local {
            let current = self.active.as_ref().is_some_and(|h| h.name == *name);
            let info = if protected {
                tr!("Protected default branch", "Branche principale protégée")
            } else if self.active.is_none() {
                tr!(
                    "Check out a local branch to check the merge",
                    "Active une branche locale pour vérifier la fusion"
                )
            } else if current {
                tr!(
                    "Cannot delete the current branch",
                    "Impossible de supprimer la branche active"
                )
            } else {
                tr!(
                    "Only if merged. Keeps the GitHub branch",
                    "Uniquement si déjà fusionnée, conserve GitHub"
                )
            };
            if tile(
                ui,
                ic::TRASH,
                tr!("Delete locally", "Supprimer sur ce PC"),
                info,
                RED,
                !protected && !current && self.active.is_some(),
            ) {
                return Step::Open(Stage::Review(Action::DeleteLocal));
            }
        }
        if remote {
            let info = if protected {
                tr!("Protected default branch", "Branche principale protégée")
            } else if !self.online {
                tr!("GitHub paused", "GitHub en pause")
            } else if !write {
                tr!("Read only on GitHub", "Lecture seule sur GitHub")
            } else {
                tr!(
                    "Removes it for everyone. Keeps the local branch",
                    "Pour tous les collaborateurs, conserve le PC"
                )
            };
            if tile(
                ui,
                ic::TRASH,
                tr!("Delete on GitHub", "Supprimer sur GitHub"),
                info,
                RED,
                self.online && write && !protected,
            ) {
                return Step::Open(Stage::Review(Action::DeleteGitHub));
            }
        }
        Step::Stay
    }

    fn ide(&self, ui: &mut Ui, editor: &mut Editor, prefer_remote: bool) -> Step {
        ui.horizontal(|ui| {
            for ed in [Editor::Cursor, Editor::Code] {
                let selected = *editor == ed;
                let label = RichText::new(ed.label())
                    .strong()
                    .size(15.)
                    .color(if selected { ACCENT } else { TEXT });
                let btn = Button::new(label)
                    .corner_radius(8.)
                    .fill(if selected { TINT } else { SIDE })
                    .stroke(Stroke::new(1_f32, if selected { ACCENT } else { LINE }));
                if ui.add_sized([221., 38.], btn).clicked() {
                    *editor = ed;
                }
            }
        });
        let ed = *editor;
        if let Some(l) = self.local {
            if let (Some(head), Some(current)) = (self.local_tip(), &self.active)
                && head.name != current.name
            {
                let info = tr_format!(
                    "{} → {}, clean working tree required",
                    "{} → {}, dossier propre requis",
                    current.name,
                    head.name
                );
                if tile(
                    ui,
                    ic::SWAP,
                    tr!("Switch branch and open", "Activer la branche et ouvrir"),
                    &info,
                    ACCENT,
                    true,
                ) {
                    let plan = self.plan(
                        head,
                        Action::Switch {
                            current: current.clone(),
                        },
                    );
                    return Step::Submit(Job::Open(ed, l.path.clone(), Some(plan)));
                }
            }
            let info = tr_format!(
                "{}, keep current branch",
                "{}, aucun changement de branche",
                branch_label(&l.branch)
            );
            if tile(
                ui,
                ic::FOLDER_OPEN,
                tr!("Open current folder", "Ouvrir le dossier actuel"),
                &info,
                MINT,
                true,
            ) {
                return Step::Submit(Job::Open(ed, l.path.clone(), None));
            }
        }
        let clone =
            self.branch.local.is_none() || prefer_remote && self.branch.state != State::Equal;
        if let Some(head) = self.remote_tip().filter(|_| clone) {
            let info = if self.online {
                tr!(
                    "Choose a parent folder for the new clone",
                    "Choisir le dossier parent du nouveau clone"
                )
            } else {
                tr!("GitHub paused", "GitHub en pause")
            };
            if tile(
                ui,
                ic::CLOUD_ARROW_DOWN,
                tr!(
                    "Clone this branch and open",
                    "Cloner cette branche et ouvrir"
                ),
                info,
                BLUE,
                self.online,
            ) {
                return Step::Submit(Job::Clone(ed, self.repo.full().to_owned(), head));
            }
        }
        if self.local.is_none() && self.branch.remote.is_none() {
            ui.label(tr!(
                "This repository has no branches to clone.",
                "Aucune branche à cloner dans ce dépôt."
            ));
        }
        if !self.online && self.local.is_none() {
            ui.label(tr!(
                "Resume GitHub sync to clone this repository.",
                "Réactive GitHub pour cloner ce dépôt."
            ));
        }
        Step::Stay
    }

    fn approved(&self, action: &Action, typed: &str) -> bool {
        if action.remote() && !self.online {
            return false;
        }
        if action.deletion() && (self.protected() || typed != self.branch.name) {
            return false;
        }
        match action {
            Action::MergeGitHub { into } => {
                into.name != self.branch.name
                    && self
                        .repo
                        .remote
                        .as_ref()
                        .and_then(|r| r.heads.get(&into.name))
                        == Some(&into.oid)
            }
            Action::MergeLocal { into, .. } => {
                into.name != self.branch.name
                    && self.local.and_then(|l| l.heads.get(&into.name)) == Some(&into.oid)
            }
            Action::DeleteLocal => self
                .active
                .as_ref()
                .is_some_and(|a| a.name != self.branch.name),
            _ => true,
        }
    }

    fn review(&self, ui: &mut Ui, action: &mut Action, typed: &mut String) -> Step {
        let src = match action {
            Action::MergeGitHub { .. } | Action::DeleteGitHub => self.remote_tip(),
            _ => self.local_tip(),
        };
        let Some(src) = src else {
            return Step::Close;
        };
        let name = &self.branch.name;
        caption(ui, "Commit", short(&src.oid), TEXT);
        let info = match action {
            Action::MergeGitHub { into } => {
                let Some(g) = self.repo.remote.as_ref() else {
                    return Step::Close;
                };
                destination(
                    ui,
                    tr!("GitHub target", "Destination sur GitHub"),
                    name,
                    &g.heads,
                    into,
                );
                tr!(
                    "Merge directly on GitHub. Branch protection rules apply. No pull request will be created.",
                    "Fusion directe sur GitHub. Les règles de protection s’appliquent. Aucune pull request ne sera créée."
                )
            }
            Action::MergeLocal { current, into } => {
                let Some(l) = self.local else {
                    return Step::Close;
                };
                caption(ui, tr!("Current", "Active"), &current.name, TEXT);
                destination(
                    ui,
                    tr!("Local target", "Destination sur ce PC"),
                    name,
                    &l.heads,
                    into,
                );
                if current.name != into.name {
                    tr!(
                        "GitLuneo checks your working tree, switches to the target branch and merges the selected branch into it. You stay on the target branch. Nothing is pushed.",
                        "GitLuneo vérifie le dossier, active la destination et y fusionne la branche choisie. Le dossier reste sur la destination. Aucun push."
                    )
                } else {
                    tr!(
                        "Merge into the current branch. Stop if the working tree has changes or there is a conflict. Nothing is pushed.",
                        "La fusion se fait dans la branche active. Elle s’arrête si le dossier est modifié ou si un conflit est détecté. Aucun push."
                    )
                }
            }
            Action::Push { previous } => {
                caption(
                    ui,
                    "GitHub",
                    previous
                        .as_deref()
                        .map(short)
                        .unwrap_or(tr!("New branch", "Nouvelle branche")),
                    MINT,
                );
                tr!(
                    "Push committed changes to the branch with the same name on GitHub. This is a regular push.",
                    "Envoie seulement les commits enregistrés vers la branche du même nom sur GitHub. Aucun push forcé."
                )
            }
            Action::Switch { current } => {
                caption(ui, tr!("From", "Depuis"), &current.name, MUTED);
                tr!(
                    "Switch the branch in this local folder. Uncommitted changes will block the switch.",
                    "Modifie la branche active du dossier local. Les changements non enregistrés bloquent cette opération."
                )
            }
            Action::DeleteLocal => {
                tr!(
                    "Delete the local branch if it has been merged into the current branch. The GitHub branch will remain.",
                    "Retire la branche locale si elle est intégrée à la branche active. La branche GitHub est conservée."
                )
            }
            Action::DeleteGitHub => {
                tr!(
                    "Delete this branch on GitHub for all collaborators. Unmerged commits may become inaccessible.",
                    "Supprime la branche sur GitHub pour tous les collaborateurs. Les commits non fusionnés pourraient devenir inaccessibles."
                )
            }
        };
        let deletion = action.deletion();
        ui.add_space(5.);
        ui.label(
            RichText::new(info)
                .size(14.)
                .color(if deletion { RED } else { MUTED }),
        );
        if deletion {
            ui.label(tr!(
                "Type the exact branch name to confirm.",
                "Recopie le nom exact de la branche pour confirmer."
            ));
            ui.add(
                TextEdit::singleline(typed)
                    .desired_width(441.)
                    .hint_text(tr!("Branch name", "Nom de la branche")),
            );
        }
        let valid = self.approved(action, typed);
        ui.add_space(10.);
        ui.horizontal(|ui| {
            if ui
                .add_sized([135., 39.], Button::new(tr!("Back", "Retour")).fill(RAISED))
                .clicked()
            {
                return Step::Open(Stage::Menu);
            }
            let color = if deletion {
                C::from_rgb(185, 57, 79)
            } else {
                PRIMARY_DARK
            };
            let text = RichText::new(action.verb()).color(C::WHITE).strong();
            let button = Button::new(text).min_size(vec2(310., 39.)).fill(color);
            if ui.add_enabled(valid, button).clicked() {
                return Step::Submit(Job::Run(self.plan(src, action.clone())));
            }
            Step::Stay
        })
        .inner
    }
}

fn destination(
    ui: &mut Ui,
    label: &str,
    name: &str,
    heads: &std::collections::BTreeMap<String, String>,
    into: &mut Head,
) {
    ui.label(RichText::new(label).color(MUTED));
    let choice = if into.name.is_empty() {
        tr!("Select a branch…", "Sélectionner une branche…")
    } else {
        &into.name
    };
    ComboBox::from_id_salt(label)
        .width(442.)
        .selected_text(choice)
        .show_ui(ui, |ui| {
            for (n, id) in heads {
                if n != name && ui.selectable_label(n == &into.name, n).clicked() {
                    *into = Head::new(n, id);
                }
            }
        });
    if !into.name.is_empty() {
        caption(ui, tr!("Target", "Cible"), short(&into.oid), MINT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn branch_deletion_requires_the_exact_name_and_an_eligible_target() {
        let repo = Repo {
            remote: Some(Remote {
                default_branch: "trunk".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut branch = Branch {
            name: "topic/chat".into(),
            local: Some("a".repeat(40)),
            remote: Some("a".repeat(40)),
            tracking: None,
            state: State::Equal,
        };
        let mut selected = Selection {
            repo: &repo,
            branch: &branch,
            local: None,
            active: Some(Head::new("trunk", &"b".repeat(40))),
            online: true,
        };
        for action in [Action::DeleteLocal, Action::DeleteGitHub] {
            for typed in ["", "topic", "topic/chat ", "Topic/chat"] {
                assert!(!selected.approved(&action, typed));
            }
            assert!(selected.approved(&action, "topic/chat"));
        }
        selected.online = false;
        assert!(!selected.approved(&Action::DeleteGitHub, "topic/chat"));
        selected.active = selected.local_tip();
        assert!(!selected.approved(&Action::DeleteLocal, "topic/chat"));
        for protected in ["trunk", "main", "master"] {
            branch.name = protected.into();
            let selected = Selection {
                repo: &repo,
                branch: &branch,
                local: None,
                active: None,
                online: true,
            };
            assert!(!selected.approved(&Action::DeleteGitHub, protected));
        }
    }
}

#[test]
fn no_remote_job_is_scheduled_in_read_only_mode() {
    let mut app = App::new(&egui::Context::default());
    app.prefs.offline = false;
    for action in [
        Action::Push { previous: None },
        Action::DeleteGitHub,
        Action::MergeGitHub {
            into: Head::new("main", &"b".repeat(40)),
        },
    ] {
        let plan = Plan {
            action,
            repo: Some("demo/project".into()),
            directory: None,
            source: Head::new("topic", &"a".repeat(40)),
            default: "main".into(),
        };
        app.run_job(Job::Run(plan));
        assert!(app.running.is_none());
        assert_eq!(app.toast.take().unwrap().1, gitluneo::auth::read_only());
    }
}
