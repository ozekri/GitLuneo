use super::{Offer, check, download, install};
use crate::{App, actions, paint::*};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const PERIOD: Duration = Duration::from_secs(6 * 3600);
const START: Duration = Duration::from_secs(5);

enum Event {
    Checked(anyhow::Result<Option<Offer>>),
    Progress(usize),
    Preparing,
    Prepared(anyhow::Result<install::Ticket>),
}
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Downloading(usize),
    Preparing,
    Closing,
    Message(String),
}

#[derive(Default)]
pub struct Updater {
    next: Option<Instant>,
    offer: Option<Offer>,
    phase: Phase,
    visible: bool,
    later: bool,
    rx: Option<mpsc::Receiver<Event>>,
    cancel: Arc<AtomicBool>,
}

impl Updater {
    pub fn start(&mut self, ctx: &Context) {
        self.next = Some(Instant::now() + START);
        ctx.request_repaint_after(START);
    }
    pub fn modal(&self) -> bool {
        self.visible
    }
    pub fn banner(&self) -> bool {
        self.offer.is_some() && !self.later
    }
    pub(crate) fn version(&self) -> Option<&str> {
        self.offer.as_ref().map(|o| o.tag.as_str())
    }
    pub(crate) fn show_offer(&mut self) {
        if self.offer.is_some() && self.rx.is_none() {
            self.phase = Phase::Idle;
            self.visible = true;
        }
    }
    pub fn closing(&self) -> bool {
        matches!(self.phase, Phase::Closing)
    }

    fn task(
        &mut self,
        ctx: &Context,
        job: impl FnOnce(Box<dyn Fn(Event) -> bool + Send>) -> Event + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        let wake = ctx.clone();
        let progress = tx.clone();
        thread::spawn(move || {
            let end = job(Box::new(move |event| {
                let sent = progress.send(event).is_ok();
                if sent {
                    wake.request_repaint()
                }
                sent
            }));
            if tx.send(end).is_ok() {
                ctx.request_repaint()
            }
        });
    }
    fn check(&mut self, ctx: &Context, manual: bool) {
        if self.rx.is_some() {
            return;
        }
        self.visible = manual;
        self.next = Some(Instant::now() + PERIOD);
        self.phase = Phase::Checking;
        self.task(ctx, |_| Event::Checked(check()));
    }
    fn begin(&mut self, ctx: &Context) {
        let Some(offer) = self.offer.clone() else {
            return;
        };
        if self.rx.is_some() {
            return;
        }
        self.phase = Phase::Downloading(0);
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        self.task(ctx, move |post| {
            let result = (|| {
                let bytes = download(&offer, |n| {
                    !cancel.load(Ordering::Relaxed) && post(Event::Progress(n))
                })?;
                anyhow::ensure!(
                    !cancel.load(Ordering::Relaxed) && post(Event::Preparing),
                    tr!("Canceled.", "Annulé.")
                );
                install::prepare(&offer, &bytes)
            })();
            Event::Prepared(result)
        });
    }
    fn dismiss(&mut self) {
        if matches!(self.phase, Phase::Downloading(_)) {
            self.cancel.store(true, Ordering::Relaxed);
            self.rx = None;
        }
        if !matches!(self.phase, Phase::Checking) {
            self.phase = Phase::Idle;
        }
        self.visible = false;
        self.later = true;
    }
    fn failure(&mut self, err: anyhow::Error) {
        self.phase = Phase::Message(err.to_string());
    }
    fn tick(&mut self, ctx: &Context, auto: bool, free: bool) {
        use mpsc::TryRecvError;
        while let Some(rx) = &self.rx {
            let event = match rx.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.phase = Phase::Message(
                        tr!("Check interrupted.", "Vérification interrompue.").into(),
                    );
                    break;
                }
            };
            match event {
                Event::Checked(result) => {
                    self.rx = None;
                    match result {
                        Ok(Some(offer)) => {
                            self.offer = Some(offer);
                            self.later = false;
                            self.phase = Phase::Idle;
                        }
                        Ok(None) => {
                            self.offer = None;
                            self.phase = Phase::Message(
                                tr!(
                                    "You're using the latest stable version.",
                                    "Tu utilises la dernière version stable."
                                )
                                .into(),
                            );
                        }
                        Err(e) => self.failure(e),
                    }
                }
                Event::Progress(n) => self.phase = Phase::Downloading(n),
                Event::Preparing => self.phase = Phase::Preparing,
                Event::Prepared(result) => {
                    self.rx = None;
                    if !free {
                        self.phase = Phase::Message(
                            tr!(
                                "Finish the current operation, then try again.",
                                "Termine l’opération en cours, puis réessaie."
                            )
                            .into(),
                        );
                        continue;
                    }
                    match result.and_then(|ticket| ticket.approve()) {
                        Ok(()) => {
                            self.phase = Phase::Closing;
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        Err(e) => self.failure(e),
                    }
                }
            }
        }
        if auto
            && !self.visible
            && self.rx.is_none()
            && let Some(next) = self.next
        {
            let now = Instant::now();
            if now >= next {
                self.check(ctx, false)
            } else {
                ctx.request_repaint_after(next - now)
            }
        }
    }
    pub fn sidebar(&mut self, ui: &Ui, side: Rect) {
        if !self.banner() {
            return;
        }
        let offer = self.offer.as_ref().unwrap();
        let compact = side.width() < 100.;
        let area = rect(12., side.bottom() - 204., side.width() - 24., 62.);
        let resp = hit(ui, area, "new-release");
        fill(
            ui,
            area,
            10.,
            tint(ACCENT, SIDE, 0.10 + 0.07 * hover(&resp)),
        );
        icon(
            ui,
            pos2(34., area.center().y),
            ic::DOWNLOAD_SIMPLE,
            20.,
            ACCENT,
        );
        if !compact {
            bold(
                ui,
                pos2(54., area.top() + 21.),
                tr!("Update", "Mise à jour"),
                14.,
                ACCENT,
            );
            clip(
                ui,
                pos2(54., area.top() + 42.),
                area.width() - 47.,
                &tr_format!(
                    "{}   {:.1} MB",
                    "{}   {:.1} Mo",
                    offer.tag,
                    offer.size as f32 / 1e6
                ),
                12.5,
                TEXT,
                false,
            );
        }
        if resp
            .on_hover_text(tr!("View update", "Afficher la mise à jour"))
            .clicked()
        {
            if self.rx.is_none() {
                self.phase = Phase::Idle;
            }
            self.visible = true;
        }
    }

    fn show(&mut self, ctx: &Context, free: bool) {
        if !self.visible {
            return;
        }
        let mut later = false;
        let mut start = false;
        let locked = matches!(self.phase, Phase::Preparing | Phase::Closing);
        let modal = actions::dialog("updates").show(ctx, |ui| {
            ui.set_width(386.);
            ui.spacing_mut().item_spacing = vec2(10., 14.);
            ui.heading(tr!("Updates", "Mises à jour"));
            match &self.phase {
                Phase::Checking => {
                    ui.label(tr!("Checking GitHub…", "Recherche sur GitHub…"));
                }
                Phase::Message(s) => {
                    ui.label(RichText::new(s).size(15.).color(TEXT));
                }
                Phase::Idle => {
                    if let Some(offer) = &self.offer {
                        let title = tr_format!("GitLuneo {}    {:.1} MB", "GitLuneo {}    {:.1} Mo", offer.tag, offer.size as f32 / 1e6);
                        ui.label(RichText::new(title).color(ACCENT).size(17.).strong());
                        ui.label(tr!("GitLuneo will verify the files and restart automatically. Your settings will be preserved.", "GitLuneo vérifiera les fichiers et redémarrera automatiquement. Tes réglages seront conservés."));
                        if !free {
                            ui.label(RichText::new(tr!("Wait for the current operation to finish.", "Attends la fin de l’opération en cours.")).color(GOLD));
                        }
                        ui.horizontal(|ui| {
                            later = ui.add_sized([120., 38.], Button::new(tr!("Later", "Plus tard")).fill(RAISED)).clicked();
                            ui.add_enabled_ui(free, |ui| {
                                let label = RichText::new(tr!("Update and restart", "Mettre à jour et redémarrer")).strong().color(SIDE);
                                start = ui.add_sized([252., 38.], Button::new(label).fill(ACCENT)).clicked();
                            });
                        });
                        return;
                    }
                }
                Phase::Downloading(n) => {
                    let size = self.offer.as_ref().map_or(1, |o| o.size);
                    ui.label(tr_format!("Downloading    {:.1} / {:.1} MB", "Téléchargement    {:.1} / {:.1} Mo", *n as f32 / 1e6, size as f32 / 1e6));
                    ui.add(ProgressBar::new(*n as f32 / size as f32).fill(ACCENT).show_percentage());
                }
                Phase::Preparing => {
                    ui.label(tr!("Verifying files and creating a backup…", "Vérification des fichiers et sauvegarde…"));
                }
                Phase::Closing => {
                    ui.label(tr!("Restarting…", "Redémarrage…"));
                }
            }
            if !locked {
                let label = if matches!(self.phase, Phase::Downloading(_)) {
                    tr!("Cancel", "Annuler")
                } else {
                    tr!("Close", "Fermer")
                };
                later = ui.add_sized([386., 36.], Button::new(label).fill(RAISED)).clicked();
            }
        });
        if start && free {
            self.begin(ctx)
        } else if !locked && (later || modal.should_close()) {
            self.dismiss()
        }
    }
}

impl App {
    fn auto_updates(&self) -> bool {
        self.prefs.auto_updates.unwrap_or(!self.prefs.offline)
    }
    pub(crate) fn update_tick(&mut self, ctx: &Context) {
        let auto =
            self.prefs.onboarded && self.accounts.is_none() && self.auto_updates() && !cfg!(test);
        self.updates.tick(ctx, auto, self.running.is_none());
        self.inbox.release(&self.prefs, self.updates.version());
    }
    pub(crate) fn update_dialog(&mut self, ctx: &Context) {
        if self.updates.modal()
            && matches!(self.updates.phase, Phase::Idle)
            && ctx.input(|i| i.focused)
            && let Some(tag) = self.updates.version()
        {
            self.inbox.opened_release(ctx, tag);
        }
        self.updates.show(ctx, self.running.is_none());
    }
    pub(crate) fn update_settings(&mut self, ui: &mut Ui, r: Rect) {
        let area = rect(r.right() - 248., r.top(), 248., 36.);
        let offer = self.updates.offer.is_some();
        let checking = matches!(self.updates.phase, Phase::Checking);
        if button(
            ui,
            area,
            "update-check",
            if checking {
                tr!("Checking…", "Recherche en cours…")
            } else if offer {
                tr!("Update available", "Mise à jour disponible")
            } else {
                tr!("Check for updates", "Rechercher des mises à jour")
            },
            if offer {
                ic::DOWNLOAD_SIMPLE
            } else {
                ic::ARROW_CLOCKWISE
            },
            offer,
        ) {
            if checking || offer {
                if !checking {
                    self.updates.phase = Phase::Idle;
                }
                self.updates.visible = true;
            } else {
                self.updates.check(ui.ctx(), true);
            }
        }
        let mut auto = self.auto_updates();
        let control = Checkbox::new(
            &mut auto,
            RichText::new(tr!("Automatic", "Automatique"))
                .color(MUTED)
                .size(13.),
        );
        let response = ui.put(rect(r.right() - 351., r.top() + 1., 100., 34.), control);
        if response.on_hover_text(tr!("Check GitHub at startup and every 6 hours. When enabled, checks also run in local mode.", "Recherche sur GitHub au démarrage puis toutes les 6 heures. Si tu coches cette case, la recherche reste active en mode local.")).changed() {
            self.prefs.auto_updates = Some(auto);
            if auto {
                self.updates.start(ui.ctx())
            }
            self.save_settings();
        }
    }
}

#[cfg(any(test, feature = "qa"))]
impl Updater {
    pub fn preview(&mut self, step: u8) {
        self.offer = Some(Offer {
            tag: "v0.5.1".into(),
            size: 4_950_000,
            hash: [0; 32],
            document: vec![],
        });
        self.visible = step > 0;
        self.phase = if step == 2 {
            Phase::Downloading(2_960_000)
        } else {
            Phase::Idle
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_are_deferred_and_local_mode_stays_quiet() {
        let ctx = Context::default();
        let mut u = Updater::default();
        u.start(&ctx);
        u.tick(&ctx, true, true);
        assert!(u.rx.is_none());
        assert_eq!(PERIOD.as_secs(), 21600);
        u.next = Some(Instant::now());
        u.tick(&ctx, false, true);
        assert!(u.rx.is_none());
        let next = Instant::now() + PERIOD;
        u.next = Some(next);
        u.tick(&ctx, true, true);
        assert_eq!(u.next, Some(next));
        assert!(u.rx.is_none());
    }
    #[test]
    fn a_deferred_update_remains_available_in_settings() {
        let mut u = Updater::default();
        u.preview(1);
        assert!(u.banner());
        u.dismiss();
        assert!(!u.modal() && !u.banner() && u.offer.is_some());
        u.preview(2);
        u.dismiss();
        assert!(u.cancel.load(Ordering::Relaxed) && !u.closing());
    }
}
