//! Scheduling for both the visible window and the tray. All deadlines use
//! monotonic time and the existing event loop, with no background polling thread.
use super::*;

mod events;
#[cfg(test)]
mod tests;

const FOCUS_INTERVAL: Duration = Duration::from_secs(30);
const SYNC_INTERVAL: Duration = Duration::from_secs(120);
const RETRY_DELAY: Duration = Duration::from_secs(300);

pub(super) struct Refresh {
    pub busy: bool,
    pub scanning: bool,
    pub focusing: bool,
    pub scan_counts: (usize, usize),
    next_focus: Instant,
    due: Instant,
    rescan: Instant,
}

impl Refresh {
    pub fn new(now: Instant) -> Self {
        Self {
            busy: false,
            scanning: false,
            focusing: false,
            scan_counts: (0, 0),
            next_focus: now,
            due: now + FOCUS_INTERVAL,
            rescan: now + FOCUS_INTERVAL,
        }
    }

    pub fn defer_focus(&mut self, now: Instant) {
        self.next_focus = now + FOCUS_INTERVAL;
    }

    pub fn resume(&mut self, ctx: &Context) {
        self.due = Instant::now() + Duration::from_millis(400);
        ctx.request_repaint_after(Duration::from_millis(410));
    }

    fn finished(&mut self, now: Instant, ok: bool) {
        self.busy = false;
        self.defer_focus(now);
        self.due = now + if ok { SYNC_INTERVAL } else { RETRY_DELAY };
    }
}

impl App {
    pub(super) fn tick(&mut self, ctx: &Context) {
        let now = Instant::now();
        self.start_due(ctx, now);
        self.handle_events(now);
        self.schedule_wake(ctx, now);
    }

    fn request_focus(&mut self, full: String, now: Instant) {
        self.refresh.focusing = self.work.tx.send(Request::Focus(full)).is_ok();
        self.refresh.defer_focus(now);
    }

    pub(super) fn scan(&mut self) {
        self.refresh.scanning = true;
        self.refresh.rescan = Instant::now() + Duration::from_secs(600);
        let _ = self.work.disk.send(Task::Scan(self.prefs.roots.clone()));
    }

    pub(super) fn refresh_local(&mut self) {
        self.refresh.rescan =
            Instant::now() + Duration::from_secs(if self.inbox.sleeping { 900 } else { 300 });
        if !self.refresh.scanning {
            let _ = self.work.disk.send(Task::Refresh(
                self.snap.locals.iter().map(|l| l.path.clone()).collect(),
            ));
        }
    }

    fn can_sync(&self) -> bool {
        !self.refresh.busy
            && !self.prefs.offline
            && self.accounts.is_none()
            && !self.prefs.account.is_empty()
    }

    pub(super) fn sync(&mut self) {
        if !self.can_sync() {
            return;
        }
        self.refresh.busy = self
            .work
            .tx
            .send(Request::Sync(self.prefs.account.clone()))
            .is_ok();
    }

    fn start_due(&mut self, ctx: &Context, now: Instant) {
        if now >= self.refresh.due {
            self.sync();
        }
        if !self.refresh.scanning && now >= self.refresh.rescan && !self.prefs.roots.is_empty() {
            self.refresh_local();
        }
        if self.can_sync()
            && !self.refresh.focusing
            && !self.inbox.sleeping
            && self.warning.is_empty()
            && matches!(self.page, Page::Detail | Page::Graph)
            && ctx.input(|i| i.focused)
            && now >= self.refresh.next_focus
            && self.refresh.due > now + Duration::from_secs(8)
            && let Some(remote) = self.current().and_then(|r| r.remote.as_ref())
        {
            self.request_focus(remote.full.clone(), now);
        }
    }

    fn schedule_wake(&mut self, ctx: &Context, now: Instant) {
        // Wake on real deadlines, even after input resets the idle timer.
        let mut wake = Duration::from_secs(if self.inbox.sleeping { 900 } else { 30 });
        if !self.refresh.scanning && !self.prefs.roots.is_empty() {
            wake = wake.min(self.refresh.rescan.saturating_duration_since(now));
        }
        if !self.refresh.busy
            && !self.refresh.focusing
            && self.accounts.is_none()
            && self.warning.is_empty()
            && let Some(next) = self
                .inbox
                .workflows(&self.prefs, &self.snap, &self.work, now)
        {
            wake = wake.min(next.saturating_duration_since(now));
        }
        if self.can_sync() {
            wake = wake.min(self.refresh.due.saturating_duration_since(now));
            if !self.inbox.sleeping
                && matches!(self.page, Page::Detail | Page::Graph)
                && self.refresh.next_focus > now
            {
                wake = wake.min(self.refresh.next_focus - now);
            }
        }
        ctx.request_repaint_after(wake);
        if self
            .toast
            .as_ref()
            .is_some_and(|(t, _)| t.elapsed() > Duration::from_secs(5))
        {
            self.toast = None;
        }
        if let Some((t, _)) = &self.toast {
            ctx.request_repaint_after(Duration::from_secs(5).saturating_sub(t.elapsed()));
        }
    }
}
