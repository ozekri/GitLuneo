//! Drain worker replies in arrival order, then update the repository list once.
use super::*;

impl App {
    pub(super) fn handle_events(&mut self, now: Instant) {
        let mut rebuild = false;
        let mut focused = None;
        while let Ok(event) = self.work.rx.try_recv() {
            match event {
                Event::AccessChanged(result) => self.access_changed(result),
                Event::Accounts(result, available) => {
                    if let Some(picker) = &mut self.accounts {
                        picker.listed(result, available);
                    }
                }
                Event::Sync(result) => {
                    self.refresh.finished(now, result.is_ok());
                    rebuild |= self.accept_sync(result);
                }
                Event::Focus(full, result) => {
                    self.refresh.focusing = false;
                    if self.prefs.offline || self.refresh.busy {
                        continue;
                    }
                    match result {
                        Ok(next) if next.full == full => {
                            if self.inbox.refresh_remote(&self.prefs, &mut self.snap, next) {
                                // Several targets in a single batch are still one rebuild.
                                rebuild |= focused.replace(full).is_some();
                            }
                        }
                        Ok(_) => self.sync(),
                        Err(msg) => self.note(tr_format!(
                            "Could not refresh repository: {msg}",
                            "Actualisation du dépôt indisponible : {msg}"
                        )),
                    }
                }
                Event::Scan(roots, locals, skipped, missing) => {
                    if self.prefs.roots == roots {
                        self.accept_scan(locals, skipped, missing);
                        rebuild = true;
                    }
                }
                Event::Refs(local) => rebuild |= self.local_refresh(local, true),
                Event::Update(local) => rebuild |= self.local_refresh(local, false),
                Event::Failures(ticket, repo, page) => {
                    self.inbox
                        .failures(&self.prefs, &self.snap, ticket, repo, page);
                }
                Event::Previews(data) => self.inbox.previews(data),
                Event::Folder(path) => {
                    if !self.prefs.roots.contains(&path) {
                        self.prefs.roots.push(path);
                        self.save_workspace();
                        self.scan();
                        self.note(
                            tr!(
                                "Looking for repositories…",
                                "Recherche des dépôts en cours…"
                            )
                            .into(),
                        );
                    }
                }
                Event::Created(Ok(name)) => {
                    self.new_branch = None;
                    self.running = None;
                    self.confirm_exit = false;
                    self.note(tr_format!(
                        "Created local branch “{name}”.",
                        "Branche locale « {name} » créée."
                    ));
                }
                Event::Delta(key, data) => {
                    if key == self.delta_id {
                        self.changes = data;
                    }
                }
                Event::HistoryPart(id, data) => {
                    if self.explorer.ticket == id {
                        self.explorer.data.receive(data, self.explorer.depth);
                    }
                }
                Event::HistoryDone(id, err) => self.history_done(id, err),
                Event::Operation(outcome) => self.operation_done(outcome, now),
                Event::Checks(repo, list, result) => {
                    if self.tab == Tab::Checks(list)
                        && self.current().is_some_and(|r| r.full() == repo)
                    {
                        self.checks = Some(result);
                    }
                }
                Event::Created(Err(e)) => {
                    self.running = None;
                    self.confirm_exit = false;
                    self.failed_job = Some(e);
                }
                Event::Error(e) => self.note(e),
            }
        }
        if rebuild {
            self.rebuild();
        } else if let Some(full) = focused {
            self.refresh_view(&full);
        }
    }

    fn operation_done(&mut self, outcome: Outcome, now: Instant) {
        self.running = None;
        self.confirm_exit = false;
        if let Some(path) = outcome.local {
            let _ = self.work.disk.send(Task::Refresh(vec![path]));
        }
        if let Some(full) = outcome.remote
            && !self.prefs.offline
        {
            // The network worker serialises this behind any in-flight index.
            self.request_focus(full, now);
        }
        match outcome.result {
            Ok(message) => self.note(message),
            Err(msg) => self.failed_job = Some(msg),
        }
    }

    fn history_done(&mut self, id: u64, err: Option<String>) {
        if self.explorer.ticket == id {
            self.explorer.loading = false;
            self.explorer.problem = err;
            if std::mem::take(&mut self.explorer.pending)
                && self.explorer.problem.is_none()
                && let Some(repo) = self.current().cloned()
            {
                self.fetch_history(&repo, false);
            }
        }
    }

    fn accept_scan(&mut self, locals: Vec<Local>, skipped: usize, missing: usize) {
        self.refresh.scanning = false;
        self.refresh.scan_counts = (skipped, missing);
        let previous: HashMap<_, _> = self.snap.locals.iter().map(|l| (&l.path, l)).collect();
        for item in &locals {
            if let Some(old) = previous.get(&item.path) {
                self.inbox
                    .local_change(&self.prefs, &self.snap.remotes, old, item);
            } else {
                self.inbox.discovered(&self.prefs, item);
            }
        }
        self.snap.locals = locals;
        self.inbox.restrict(&self.prefs, &self.snap);
    }

    fn local_refresh(&mut self, mut local: Local, refs_only: bool) -> bool {
        let Some(old) = self.snap.locals.iter_mut().find(|l| l.path == local.path) else {
            return false;
        };
        if refs_only {
            local.modified = old.modified;
        }
        if *old == local {
            return false;
        }
        self.inbox
            .local_change(&self.prefs, &self.snap.remotes, old, &local);
        let renamed = old.origin != local.origin;
        *old = local;
        if renamed {
            self.inbox.restrict(&self.prefs, &self.snap);
        }
        true
    }

    pub(crate) fn rebuild(&mut self) {
        self.repos = merge(&self.snap).into_iter().map(Arc::new).collect();
        self.finish_refresh();
    }

    fn refresh_view(&mut self, full: &str) {
        let remote = self.snap.remotes.iter().find(|r| r.full == full);
        let row = self
            .repos
            .iter_mut()
            .find(|r| r.remote.as_ref().is_some_and(|r| r.full == full));
        let (Some(remote), Some(row)) = (remote, row) else {
            self.rebuild();
            return;
        };
        Arc::make_mut(row).refresh(remote);
        self.repos.sort_by(|a, b| a.order(b));
        self.finish_refresh();
    }

    fn finish_refresh(&mut self) {
        if matches!(self.page, Page::Detail | Page::Graph) {
            if let Some(r) = self.repos.iter().find(|r| r.key == self.selection) {
                self.copy = self.copy.min(r.copies.len().saturating_sub(1));
                if !self.inbox.sleeping {
                    self.compare();
                }
            } else {
                self.page = Page::Home;
            }
        }
        self.save_workspace();
    }
}
