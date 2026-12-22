use super::*;
use std::sync::mpsc;

/// Only one batch can be in flight. Scrolling never queues work for old
/// viewports. The worker and its results belong to a single explorer.
pub(super) struct Worker {
    requests: mpsc::Sender<(PathBuf, Vec<String>)>,
    results: mpsc::Receiver<(String, LineStats)>,
    remaining: usize,
}

impl Worker {
    fn new(ctx: Context) -> Self {
        let (requests, batches) = mpsc::channel::<(PathBuf, Vec<String>)>();
        let (tx, results) = mpsc::channel();
        std::thread::spawn(move || {
            for (path, ids) in batches {
                let repo = git2::Repository::open(path).ok();
                for id in ids {
                    let stats = repo
                        .as_ref()
                        .and_then(|r| gitluneo::local::line_stats(r, &id).ok())
                        .unwrap_or(LineStats::Unavailable);
                    if tx.send((id, stats)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        });
        Self {
            requests,
            results,
            remaining: 0,
        }
    }

    pub(super) fn receive(&mut self, h: &mut History) {
        while let Ok((id, lines)) = self.results.try_recv() {
            self.remaining -= 1;
            if let Some(commit) = h.commits.get_mut(&id)
                && commit.lines == LineStats::Pending
            {
                commit.lines = lines;
            }
        }
    }

    pub(super) fn request<'a>(
        worker: &mut Option<Self>,
        ctx: &Context,
        path: &std::path::Path,
        commits: impl Iterator<Item = &'a Commit>,
    ) {
        if worker.as_ref().is_some_and(|w| w.remaining > 0) {
            return;
        }
        let mut ids = Vec::new();
        for c in commits.filter(|c| c.lines == LineStats::Pending) {
            if !ids.contains(&c.id) {
                ids.push(c.id.clone());
                if ids.len() == 12 {
                    break;
                }
            }
        }
        if ids.is_empty() {
            return;
        }
        let w = worker.get_or_insert_with(|| Self::new(ctx.clone()));
        w.remaining = ids.len();
        if w.requests.send((path.to_owned(), ids)).is_err() {
            *worker = None;
        }
    }
}

#[cfg(feature = "qa")]
impl Explorer {
    pub(crate) fn loading_lines(&self) -> bool {
        self.lines.as_ref().is_some_and(|w| w.remaining > 0)
    }
}

pub(super) const WIDTH: f32 = 98.;

fn count(sign: char, n: u64) -> String {
    if n < 100_000 {
        return format!("{sign}{n}");
    }
    let mut value = n as f64;
    let mut unit = "";
    for suffix in ["k", "M", "G", "T", "P", "E"] {
        value /= 1000.;
        unit = suffix;
        if value < 999.5 {
            break;
        }
    }
    if value < 99.95 {
        let short = format!("{sign}{value:.1}{unit}");
        tr!(short, short.replace('.', ","))
    } else {
        format!("{sign}{value:.0}{unit}")
    }
}

pub(super) fn paint(ui: &Ui, p: Pos2, stats: LineStats, lit: bool) {
    if let LineStats::Known { added, removed } = stats {
        for (x, sign, n, color) in [(p.x - 4., '+', added, MINT), (p.x + 43., '−', removed, RED)]
        {
            ui.painter().text(
                pos2(x, p.y),
                Align2::RIGHT_CENTER,
                count(sign, n),
                FontId::monospace(12.2),
                if lit && n > 0 { color } else { DIM },
            );
        }
    } else {
        center(
            ui,
            p,
            if stats == LineStats::Pending {
                "…"
            } else {
                "—"
            },
            12.,
            DIM,
        );
    }
}

pub(super) fn description(stats: LineStats) -> String {
    match stats {
        LineStats::Known { added, removed } => tr_format!(
            "Lines added  +{added}    Removed  −{removed}",
            "Lignes ajoutées  +{added}    Supprimées  −{removed}"
        ),
        LineStats::Pending => tr!("Counting lines…", "Calcul des lignes…").into(),
        LineStats::Unavailable => {
            tr!("Line counts unavailable", "Nombre de lignes indisponible").into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_counts_fit_and_tooltips_keep_exact_values() {
        assert_eq!(count('+', 0), "+0");
        assert_eq!(count('−', 90_012), "−90012");
        assert_eq!(count('+', 100_000), "+100k");
        for n in [999_999, 1_000_000, 99_999_999, 1_000_000_000, u64::MAX] {
            assert!(count('−', n).chars().count() <= 6);
            let text = description(LineStats::Known {
                added: n,
                removed: 0,
            });
            assert!(text.contains(&format!("+{n}")) && text.contains("−0"));
        }
    }

    #[test]
    fn visible_commits_are_deduplicated_and_cached_without_overwriting_github() {
        let ctx = Context::default();
        let path = std::path::Path::new("example");
        let (requests, batches) = mpsc::channel();
        let (tx, results) = mpsc::channel();
        let mut worker = Some(Worker {
            requests,
            results,
            remaining: 0,
        });
        let mut h = History::default();
        let known = LineStats::Known {
            added: 5,
            removed: 3,
        };
        for id in ["one", "two", "hidden"] {
            h.commits.insert(
                id.into(),
                Commit {
                    id: id.into(),
                    ..Default::default()
                },
            );
        }
        let visible = ["one", "two", "one"].into_iter().map(|id| &h.commits[id]);
        Worker::request(&mut worker, &ctx, path, visible);
        Worker::request(&mut worker, &ctx, path, h.commits.values());
        assert_eq!(batches.try_recv().unwrap().1, ["one", "two"]);
        assert!(batches.try_recv().is_err());
        h.commits.get_mut("two").unwrap().lines = known;
        for id in ["one", "two"] {
            tx.send((id.into(), LineStats::Unavailable)).unwrap();
        }
        worker.as_mut().unwrap().receive(&mut h);
        assert_eq!(h.commits["one"].lines, LineStats::Unavailable);
        assert_eq!(h.commits["two"].lines, known);
        Worker::request(&mut worker, &ctx, path, h.commits.values());
        assert_eq!(batches.try_recv().unwrap().1, ["hidden"]);
    }
}
