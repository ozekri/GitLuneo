//! One optional, rate-bounded round-robin reader for failed GitHub Actions.
//! No polling thread or timer per repository.
use super::*;

#[derive(Default)]
struct Seen {
    etag: Option<String>,
    latest: i64,
    attempts: HashSet<(u64, u64)>,
}

#[derive(Default)]
pub(super) struct Watch {
    cursor: usize,
    generation: u64,
    pending: Option<u64>,
    next: Option<Instant>,
    seen: HashMap<String, Seen>,
}

impl Watch {
    pub(super) fn clear(&mut self) {
        self.next = None;
        self.pending = None;
        self.seen.clear();
        self.cursor = 0;
    }

    pub(super) fn restrict(&mut self, prefs: &Settings, visible: &HashSet<&str>) {
        if prefs.offline || !prefs.alerts.failures {
            self.clear();
        } else {
            self.seen
                .retain(|name, _| visible.contains(name.as_str()) && allowed(prefs, name));
        }
    }

    fn request(&mut self, now: Instant, prefs: &Settings, snap: &Snapshot) -> Option<Request> {
        if !prefs.alerts.failures
            || prefs.offline
            || snap.login.is_empty()
            || self.pending.is_some()
            || self.next.is_some_and(|t| t > now)
        {
            return None;
        }
        let eligible: Vec<_> = snap
            .remotes
            .iter()
            .filter(|r| !r.archived && allowed(prefs, &r.full))
            .collect();
        if eligible.is_empty() {
            self.next = None;
            return None;
        }
        let repo = &eligible[self.cursor % eligible.len()].full;
        self.cursor = (self.cursor + 1) % eligible.len();
        self.next = Some(now + Duration::from_secs((120 / eligible.len() as u64).max(15)));
        self.generation += 1;
        self.pending = Some(self.generation);
        Some(Request::Failures {
            account: snap.login.clone(),
            repo: repo.clone(),
            etag: self.seen.get(repo).and_then(|s| s.etag.clone()),
            ticket: self.generation,
        })
    }
}

fn allowed(prefs: &Settings, name: &str) -> bool {
    !prefs.alerts.favorites_only || prefs.stars.contains(&name.to_ascii_lowercase())
}

impl Inbox {
    pub(crate) fn workflows(
        &mut self,
        prefs: &Settings,
        snap: &Snapshot,
        work: &Workers,
        now: Instant,
    ) -> Option<Instant> {
        if !self.connected || !prefs.alerts.failures || prefs.offline || snap.login.is_empty() {
            return None;
        }
        if let Some(req) = self.watch.request(now, prefs, snap)
            && work.tx.send(req).is_err()
        {
            self.watch.clear();
        }
        self.watch.next.filter(|_| self.watch.pending.is_none())
    }

    pub(crate) fn failures(
        &mut self,
        prefs: &Settings,
        snap: &Snapshot,
        ticket: u64,
        full: String,
        page: Result<Option<FailurePage>, ()>,
    ) {
        if self.watch.pending != Some(ticket) {
            return;
        }
        self.watch.pending = None;
        if !prefs.alerts.failures
            || prefs.offline
            || !allowed(prefs, &full)
            || !snap.remotes.iter().any(|r| r.full == full)
        {
            return;
        }
        let page = match page {
            Err(()) => {
                self.watch.next = Some(Instant::now() + Duration::from_secs(300));
                return;
            }
            Ok(None) => return,
            Ok(Some(page)) => page,
        };
        let prior = self.watch.seen.remove(&full);
        let mut current = Seen {
            etag: page.etag,
            latest: prior.as_ref().map_or(0, |p| p.latest),
            ..Default::default()
        };
        for run in page.runs.into_iter().rev() {
            let key = (run.id, run.attempt);
            current.latest = current.latest.max(run.at);
            if current.attempts.insert(key)
                && prior
                    .as_ref()
                    .is_some_and(|p| run.at >= p.latest && !p.attempts.contains(&key))
            {
                self.record(
                    prefs,
                    Item::new(
                        Kind::Check(CheckId::Run {
                            id: run.id,
                            attempt: run.attempt,
                        }),
                        &full,
                        &run.workflow,
                        run.at,
                    ),
                    true,
                );
            }
        }
        self.watch.seen.insert(full, current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gitluneo::github::Failure;

    fn sample() -> (Settings, Snapshot) {
        let mut prefs = Settings::default();
        prefs.alerts.failures = true;
        let snap = Snapshot {
            login: "demo".into(),
            remotes: (0..20)
                .map(|i| Remote {
                    full: format!("demo/work{i}"),
                    archived: i == 0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        (prefs, snap)
    }

    fn result(id: u64, attempt: u64, at: i64) -> Failure {
        Failure {
            id,
            attempt,
            at,
            workflow: "Check".into(),
        }
    }

    #[test]
    fn actions_are_opt_in_single_flight_and_rate_limited() {
        let mut watch = Watch::default();
        let (mut prefs, snap) = sample();
        let at = Instant::now();
        assert!(watch.request(at, &Settings::default(), &snap).is_none());
        prefs.offline = true;
        assert!(watch.request(at, &prefs, &snap).is_none());
        prefs.offline = false;
        prefs.alerts.favorites_only = true;
        assert!(watch.request(at, &prefs, &snap).is_none());
        prefs.stars.insert("demo/work9".into());
        let Some(Request::Failures { repo, .. }) = watch.request(at, &prefs, &snap) else {
            panic!()
        };
        assert_eq!(repo, "demo/work9");
        assert!(
            watch
                .request(at + Duration::from_secs(999), &prefs, &snap)
                .is_none()
        );
        watch.clear();
        prefs.alerts.favorites_only = false;
        let Some(Request::Failures { repo, .. }) = watch.request(at, &prefs, &snap) else {
            panic!()
        };
        assert_eq!(repo, "demo/work1");
        watch.pending = None;
        assert!(
            watch
                .request(at + Duration::from_secs(14), &prefs, &snap)
                .is_none()
        );
        let Some(Request::Failures { repo, .. }) =
            watch.request(at + Duration::from_secs(15), &prefs, &snap)
        else {
            panic!()
        };
        assert_eq!(repo, "demo/work2");
    }

    #[test]
    fn no_first_page_replays_stale_account_responses_or_duplicates() {
        let mut feed = Inbox::default();
        let (prefs, mut snap) = sample();
        snap.remotes.truncate(2);
        let at = Instant::now();
        let request = |feed: &mut Inbox, n: u64| {
            let Some(Request::Failures {
                repo, ticket, etag, ..
            }) = feed
                .watch
                .request(at + Duration::from_secs(120 * n), &prefs, &snap)
            else {
                panic!("missing request")
            };
            (repo, ticket, etag)
        };
        let page = |runs| {
            Ok(Some(FailurePage {
                etag: Some("etag".into()),
                runs,
            }))
        };
        let (name, ticket, tag) = request(&mut feed, 0);
        assert!(tag.is_none());
        feed.failures(
            &prefs,
            &snap,
            ticket,
            name.clone(),
            page(vec![result(1, 1, 1)]),
        );
        assert_eq!(feed.unread(), 0);
        let (_, t, tag) = request(&mut feed, 1);
        assert_eq!(tag.as_deref(), Some("etag"));
        feed.failures(&prefs, &snap, t, name.clone(), Ok(None));
        let (_, t, _) = request(&mut feed, 2);
        feed.failures(
            &prefs,
            &snap,
            t,
            name.clone(),
            page(vec![result(2, 1, 2), result(1, 1, 1)]),
        );
        assert_eq!(feed.unread(), 1);
        let (_, t, _) = request(&mut feed, 3);
        feed.failures(
            &prefs,
            &snap,
            t,
            name.clone(),
            page(vec![result(2, 2, 3), result(1, 1, 1)]),
        );
        assert_eq!(feed.unread(), 2);
        let (_, stale, _) = request(&mut feed, 4);
        feed.reset();
        let (_, fresh, _) = request(&mut feed, 5);
        feed.failures(
            &prefs,
            &snap,
            stale,
            name.clone(),
            page(vec![result(6, 1, 4)]),
        );
        assert_eq!(feed.watch.pending, Some(fresh));
        feed.failures(&prefs, &snap, fresh, name, Err(()));
        assert_eq!(feed.unread(), 0);
        assert!(feed.watch.next.unwrap() > Instant::now() + Duration::from_secs(200));
    }
}
