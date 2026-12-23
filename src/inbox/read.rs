//! Only a focused, unobscured main window can acknowledge a notification.
//! Keep the timer on the notification so sorting and scrolling cannot transfer it.
use super::*;
use std::path::Path;

const DWELL: f64 = 0.6;

#[derive(Clone, Debug, Default)]
pub(super) struct Exposure {
    since: Option<f64>,
    visible: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Viewed<'a> {
    Change(&'a Change),
    Local(&'a Path, &'a str, &'a str),
    Remote(&'a str, &'a str, &'a str),
    Check(&'a str, CheckId),
}

impl<'a> Viewed<'a> {
    pub(crate) fn commit(
        repo: &'a Repo,
        copy: usize,
        local: bool,
        branch: &'a str,
        oid: &'a str,
    ) -> Option<Self> {
        if local {
            Some(Self::Local(&repo.copies.get(copy)?.path, branch, oid))
        } else {
            Some(Self::Remote(&repo.key, branch, oid))
        }
    }

    pub(super) fn matches(self, item: &Item) -> bool {
        match (self, &item.kind) {
            (Self::Change(change), Kind::Remote(what)) => {
                item.at == change.at
                    && item.project.eq_ignore_ascii_case(&change.full)
                    && *what == change.what
                    && item.detail == change.branch
                    && item.oid == change.tip
            }
            (Self::Local(path, branch, oid), Kind::Local(copy)) => {
                path == copy && branch == item.detail && item.oid.as_deref() == Some(oid)
            }
            (Self::Remote(key, branch, oid), Kind::Remote(what)) => {
                key == item.key
                    && branch == item.detail
                    && item.oid.as_deref() == Some(oid)
                    && (activity::is_push(what) || what == "branch_created")
            }
            (Self::Check(key, check), Kind::Check(id)) => key == item.key && check == *id,
            _ => false,
        }
    }
}

impl Inbox {
    pub(crate) fn opened_release(&mut self, ctx: &Context, tag: &str) {
        if let Some(item) = self
            .entries
            .iter_mut()
            .find(|e| e.unread && matches!(e.kind, Kind::Release) && e.detail == tag)
        {
            item.unread = false;
            ctx.request_repaint();
        }
    }

    pub(crate) fn interrupt_reading(&mut self) {
        if self.reading {
            for item in &mut self.entries {
                item.exposure = Exposure::default();
            }
            self.reading = false;
        }
    }

    pub(crate) fn begin_reading(&mut self, active: bool) {
        if active && !self.sleeping && self.entries.iter().any(|e| e.unread) {
            self.reading = true;
        } else {
            self.interrupt_reading();
        }
    }

    pub(crate) fn observe(&mut self, ui: &Ui, row: Rect, viewed: Viewed<'_>, opened: bool) {
        // ScrollArea also paints overscan rows. A click is explicit even on a clipped row.
        if !self.reading || (!opened && !ui.clip_rect().contains_rect(row.shrink(1.))) {
            return;
        }
        for item in &mut self.entries {
            if item.unread && viewed.matches(item) {
                if opened {
                    item.unread = false;
                    ui.ctx().request_repaint();
                } else {
                    item.exposure.visible = true;
                }
            }
        }
    }

    pub(crate) fn finish_reading(&mut self, ctx: &Context) {
        if !self.reading {
            return;
        }
        let now = ctx.input(|i| i.time);
        let mut next = None::<Duration>;
        for entry in &mut self.entries {
            let view = &mut entry.exposure;
            if !std::mem::take(&mut view.visible) || !entry.unread {
                view.since = None;
                continue;
            }
            let left = *view.since.get_or_insert(now) + DWELL - now;
            if left <= 0. {
                entry.unread = false;
                view.since = None;
                ctx.request_repaint();
            } else {
                let delay = Duration::from_secs_f64(left);
                next = Some(next.map_or(delay, |t| t.min(delay)));
            }
        }
        if let Some(delay) = next {
            ctx.request_repaint_after(delay);
        }
        if let Some((first, _)) = self.pending
            && !self
                .entries
                .iter()
                .any(|item| item.unread && item.id >= first)
        {
            self.pending = None;
        }
    }
}
