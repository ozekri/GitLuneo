use crate::{
    history::{Piece, Tip},
    local,
    worker::{Event, Port, Session},
};
use anyhow::{Result, bail};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

/// Limit local history walks while the remote uses independent pages of 80.
pub fn local_depth(tips: &[Tip]) -> usize {
    // Local and origin aliases at the same commit cost just one walk.
    let distinct = tips.iter().map(|t| t.oid.as_str()).collect::<HashSet<_>>();
    (8192 / distinct.len().max(1)).clamp(80, 512)
}

pub struct Load {
    pub comparison: Option<crate::history::base::Comparison>,
    pub repo: Option<String>,
    pub path: Option<PathBuf>,
    pub tips: Vec<Tip>,
    pub cursors: std::collections::HashMap<String, String>,
    pub limit: usize,
    pub account: String,
    pub offline: bool,
}

#[derive(Default)]
pub struct Loader {
    generation: Arc<AtomicU64>,
    session: Session,
    tx: Option<mpsc::Sender<(u64, Load)>>,
}
impl Loader {
    pub(crate) fn new(session: Session) -> Self {
        Self {
            session,
            ..Default::default()
        }
    }
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
    pub fn fetch(&mut self, job: Load, port: Port) -> u64 {
        let generation = self.generation.clone();
        let session = self.session.clone();
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<(u64, Load)>();
            std::thread::spawn(move || {
                for (id, job) in rx {
                    let active = || generation.load(Ordering::Relaxed) == id;
                    if !active() {
                        continue;
                    }
                    let send = |batch| {
                        if active() {
                            port.send(Event::HistoryPart(id, batch))
                        }
                    };
                    let result = job.load(&session, active, send);
                    if active() {
                        port.send(Event::HistoryDone(id, result.err().map(|e| e.to_string())));
                    }
                }
            });
            tx
        });
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = tx.send((id, job));
        id
    }
}
impl Load {
    fn load(
        &self,
        session: &Session,
        active: impl Fn() -> bool,
        send: impl Fn(Piece),
    ) -> Result<()> {
        let mut unique = BTreeMap::new();
        for tip in &self.tips {
            // A local-only SHA must never be submitted to a remote API.
            *unique.entry(tip.oid.clone()).or_insert(false) |= tip.online();
        }
        let mut remote = vec![];
        let mut unavailable = 0;
        let mut ready = vec![];
        let git = self
            .path
            .as_ref()
            .and_then(|path| git2::Repository::open(path).ok());
        let shallow = git.as_ref().is_some_and(|g| g.is_shallow());
        let mut reader = git
            .as_ref()
            .and_then(|g| local::HistoryReader::new(g, unique.len() > 1).ok());
        // Prioritize the checked-out and default branches on the first page.
        for tip in &self.tips {
            let Some((sha, online)) = unique.remove_entry(&tip.oid) else {
                continue;
            };
            if !active() {
                return Ok(());
            }
            if online && !self.offline && self.cursors.contains_key(&sha) {
                remote.push(sha);
                continue;
            }
            let local = reader
                .as_mut()
                .and_then(|r| r.read(&sha, self.limit.saturating_add(1), &active).ok());
            if !active() {
                return Ok(());
            }
            if let Some(commits) = local.filter(|v| {
                !v.is_empty() && (!online || self.offline || !shallow || v.len() > self.limit)
            }) {
                ready.push((sha, commits));
                if ready.len() >= 32 {
                    send(Piece::Local(std::mem::take(&mut ready)));
                }
            } else if online {
                remote.push(sha);
            } else {
                unavailable += 1;
            }
        }
        if !ready.is_empty() {
            send(Piece::Local(ready));
        }
        if !remote.is_empty() && active() {
            if self.offline {
                bail!(tr!(
                    "GitHub sync is paused. Only commits available on this PC are shown.",
                    "GitHub en pause. Seuls les commits disponibles sur ce PC sont affichés."
                ));
            }
            let Some(name) = &self.repo else {
                bail!(tr!(
                    "No GitHub remote available.",
                    "Aucune origine GitHub disponible."
                ))
            };
            let api = session.connect(&self.account)?;
            let mut missing = 0;
            for chunk in remote.chunks(8) {
                if !active() {
                    return Ok(());
                }
                let batch = api.histories(name, chunk, &self.cursors, 80)?;
                missing += chunk.len() - batch.len();
                if active() && !batch.is_empty() {
                    send(Piece::GitHub(batch));
                }
            }
            if missing > 0 {
                tr_bail!(
                    "Missing refs on GitHub: {missing}. Refresh the repository.",
                    "{missing} référence(s) introuvable(s) sur GitHub. Actualisez le dépôt."
                );
            }
        }
        if unavailable > 0 {
            tr_bail!(
                "Missing refs on this PC: {unavailable}. Refresh the repository.",
                "{unavailable} référence(s) introuvable(s) sur ce PC. Actualisez le dépôt."
            );
        }
        if let Some(request) = &self.comparison
            && active()
            && let Some(base) = request.resolve(
                git.as_ref(),
                self.repo.as_deref().filter(|_| !self.offline),
                session,
                &self.account,
                &active,
            )
        {
            send(Piece::Base(base));
        }
        Ok(())
    }
}
