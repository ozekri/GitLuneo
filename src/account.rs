//! GitHub authorization is handled by Git Credential Manager, off the UI thread.
use super::*;
use gitluneo::auth;

#[cfg(test)]
mod tests;
mod ui;

// No old OAuth credential or Git login should trigger requests on upgrade.
// Keep the snapshot and favorites for a reconnect to the same account.
pub(super) fn prepare_session(prefs: &mut Settings, snap: &Snapshot) -> bool {
    prefs.account.clone_from(&snap.login);
    if prefs.account.is_empty() {
        prefs.offline = true;
        return false;
    }
    prefs.onboarded = true;
    if !prefs.gcm {
        prefs.offline = true;
        return true;
    }
    false
}

#[derive(Default)]
pub(super) struct Picker {
    accounts: Vec<String>,
    loading: bool,
    missing_git: bool,
    pub connecting: Option<String>,
    pub flow: Option<auth::SignIn>,
    problem: String,
    reset: bool,
    legacy: bool,
    privacy: bool,
    pub(super) write: bool,
    revoke: bool,
    from_settings: bool,
}

impl Picker {
    pub fn privacy(work: &Workers, legacy: bool) -> Self {
        Self {
            privacy: true,
            legacy,
            ..Self::load(work)
        }
    }
    pub fn migration(work: &Workers) -> Self {
        Self {
            legacy: true,
            ..Self::load(work)
        }
    }

    pub fn load(work: &Workers) -> Self {
        Self {
            loading: !cfg!(test) && work.tx.send(Request::Accounts).is_ok(),
            ..Default::default()
        }
    }
    pub fn listed(&mut self, data: Result<Vec<String>, String>, available: bool) {
        self.missing_git = !available;
        self.loading = false;
        match data {
            Ok(accounts) => {
                self.accounts = accounts;
            }
            Err(err) => self.problem = err,
        }
    }
}

impl App {
    pub(super) fn set_write_access(&mut self, enabled: bool) {
        self.write_enabled = false;
        self.refresh.busy = self
            .work
            .tx
            .send(Request::SetWrite(self.prefs.account.clone(), enabled))
            .is_ok();
    }

    pub(super) fn can_change_account(&mut self) -> bool {
        if self.refresh.busy || self.running.is_some() {
            self.note(
                tr!(
                    "Wait for the current operation to finish.",
                    "Attends la fin de l’opération en cours."
                )
                .into(),
            );
            return false;
        }
        true
    }

    pub(super) fn manage_accounts(&mut self) {
        if self.can_change_account() {
            let mut picker = Picker::load(&self.work);
            picker.write = self.write_enabled;
            picker.legacy = !self.prefs.gcm && !self.snap.login.is_empty();
            self.accounts = Some(picker);
        }
    }

    pub(super) fn privacy(&mut self, revoke: bool) {
        if self.can_change_account() {
            let mut picker =
                Picker::privacy(&self.work, !self.prefs.gcm && !self.snap.login.is_empty());
            picker.write = self.write_enabled;
            picker.revoke = revoke;
            picker.from_settings = true;
            self.accounts = Some(picker);
        }
    }

    pub(super) fn confirm_reset(&mut self) {
        if self.can_change_account() {
            self.accounts = Some(Picker {
                reset: true,
                ..Picker::default()
            });
        }
    }

    pub(super) fn account_error(&mut self, error: String) {
        if let Some(picker) = &mut self.accounts {
            picker.problem = error;
        } else {
            self.warning = error;
        }
    }

    // One active GitHub cache per Windows user. No inactive account's
    // history, favorites or repository list survives a change of identity.
    pub(super) fn clear_remote(&mut self) {
        self.inbox.reset();
        self.work.loader.cancel();
        self.write_enabled = false;
        self.prefs.account.clear();
        self.prefs.stars.clear();
        self.snap.login.clear();
        self.snap.synced = 0;
        self.snap.remotes.clear();
        self.snap.changes.clear();
        self.selection.clear();
        self.current_branches = Default::default();
        self.changes.clear();
        self.delta_id.clear();
        self.query.clear();
        self.branch_query.clear();
        self.tracked = None;
        self.saved_graph = None;
        self.explorer = Default::default();
        self.checks = None;
        self.warning.clear();
        self.toast = None;
        self.filter = Filter::All;
        self.tab = Tab::Branches;
        self.back = Page::Home;
        self.page = Page::Home;
        self.copy = 0;
        self.feed = activity::Scope::All;
    }

    pub(super) fn local_mode(&mut self, reset: bool) {
        if !cfg!(test) {
            let _ = self
                .work
                .tx
                .send(Request::Forget(self.prefs.account.clone(), reset));
        }
        self.clear_remote();
        if reset {
            self.prefs = Settings {
                language: Some(Language::current()),
                ..Default::default()
            };
            self.snap = Snapshot::default();
            self.refresh.scan_counts = (0, 0);
            self.scan(); // unwatch previous directories
        }
        self.prefs.gcm = false;
        self.prefs.offline = true;
        self.prefs.onboarded = !reset;
        self.rebuild();
        self.accounts = reset.then(|| Picker::load(&self.work));
        if self.db.is_none() && !cfg!(test) || !self.warning.is_empty() {
            self.account_error(
                tr!(
                    "Can't access the cache. Some data may remain on disk.",
                    "Cache inaccessible. Les anciennes données peuvent rester sur le disque."
                )
                .into(),
            );
        }
    }

    pub(super) fn access_changed(&mut self, result: Result<bool, String>) {
        self.refresh.busy = false;
        self.write_enabled = false;
        if let Ok(enabled) = result {
            self.write_enabled = enabled;
            self.note(
                if enabled {
                    tr!(
                        "Remote writes enabled in GitLuneo.",
                        "Écriture distante activée dans GitLuneo."
                    )
                } else {
                    tr!(
                        "GitLuneo is now read only. GitHub permissions are unchanged.",
                        "GitLuneo est en lecture seule. Les droits GitHub restent inchangés."
                    )
                }
                .into(),
            );
        } else {
            // Keep the user's snapshot and favorites if the Windows vault fails.
            self.prefs.offline = true;
            self.prefs.gcm = false;
            self.stop_history();
            let _ = self.work.tx.send(Request::Reset);
            self.save_workspace();
            self.warning = tr!(
                "Could not save your access preference. Sign in again.",
                "Enregistrement impossible. Reconnecte-toi."
            )
            .into();
        }
    }

    /// The caller commits the new workspace together with any other changes in this batch.
    pub(super) fn accept_sync(&mut self, result: SyncResult) -> bool {
        let chosen = self.accounts.as_mut().and_then(|picker| {
            picker.flow = None;
            picker.connecting.take()
        });
        if self.prefs.offline && chosen.is_none() {
            return false;
        }
        let (login, remotes, write) = match result {
            Ok(data) => data,
            Err(error) => {
                self.write_enabled = false;
                self.account_error(error);
                return false;
            }
        };
        let expected = chosen.as_ref().unwrap_or(&self.prefs.account);
        if !expected.is_empty() && !login.eq_ignore_ascii_case(expected) {
            self.account_error(
                tr!(
                    "Unexpected GitHub account. Sign in again.",
                    "Compte GitHub inattendu. Reconnecte-toi."
                )
                .into(),
            );
            return false;
        }
        if chosen.is_some() {
            if !self.snap.login.eq_ignore_ascii_case(&login) {
                self.clear_remote();
            }
            self.accounts = None;
            self.prefs.onboarded = true;
            self.prefs.offline = false;
            self.page = Page::Home;
            self.stop_history();
            self.saved_graph = None;
            self.checks = None;
            self.explorer = Default::default();
        }
        self.write_enabled = write;
        self.prefs.gcm = true;
        self.prefs.account = login.clone();
        self.inbox.replace_remote(
            &self.prefs,
            &mut self.snap,
            login,
            remotes,
            chosen.is_some(),
        );
        self.warning.clear();

        if !self.inbox.sleeping && self.page == Page::Detail && matches!(self.tab, Tab::Checks(_)) {
            self.load_checks();
        }
        true
    }
}
