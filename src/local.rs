use crate::model::*;
use anyhow::{Context, Result, ensure};
use git2::{BranchType, Oid, Repository, StatusOptions};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub fn github_origin(raw: &str) -> Option<String> {
    let url = raw.trim().trim_end_matches('/');
    let path = if let Some((proto, rest)) = url.split_once("://") {
        if !matches!(proto, "https" | "http" | "ssh" | "git") {
            return None;
        }
        let (host, path) = rest.split_once('/')?;
        let host = host.rsplit('@').next()?.split(':').next()?;
        if !host.eq_ignore_ascii_case("github.com") {
            return None;
        }
        path
    } else {
        let (host, path) = url.split_once(':')?;
        if !host.rsplit('@').next()?.eq_ignore_ascii_case("github.com") {
            return None;
        }
        path
    };
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    if [owner, name].iter().any(|s| {
        s.is_empty()
            || matches!(*s, "." | "..")
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }) {
        return None;
    }
    Some(path.to_owned())
}

fn ignore(name: &str) -> bool {
    let build_output = name.starts_with("build-");
    build_output
        || matches!(
            name,
            ".git"
                | ".svn"
                | ".gradle"
                | ".venv"
                | ".cache"
                | "cache"
                | "Cache"
                | ".ruff_cache"
                | ".pytest_cache"
                | ".idea"
                | ".next"
                | ".nuxt"
                | ".cargo"
                | ".rustup"
                | ".vs"
                | "node_modules"
                | "venv"
                | "target"
                | "dist"
                | "build"
                | "__pycache__"
                | "vendor"
                | "$RECYCLE.BIN"
                | "AppData"
                | "toolchains"
                | ".nuget"
                | "Windows Kits"
                | "site-packages"
                | "cmake-build-release"
                | "cmake-build-debug"
                | "vcpkg_installed"
                | "CMakeFiles"
                | "vcpkg"
                | "vs2022"
                | "System Volume Information"
        )
}

pub fn discover(roots: &[PathBuf]) -> (Vec<PathBuf>, usize) {
    let mut stack: Vec<_> = roots.iter().map(|p| (p.clone(), 0)).collect();
    let mut visited = HashSet::new();
    let mut out = vec![];
    let mut skipped = 0;
    while let Some((path, depth)) = stack.pop() {
        if !visited.insert(path.clone()) {
            continue;
        }
        if path.join(".git").exists() {
            out.push(path);
            continue;
        }
        // Cargo registries and build caches advertise this marker.
        if depth > 0 && path.join("CACHEDIR.TAG").is_file() {
            continue;
        }
        if depth >= 8 {
            skipped += 1;
            continue;
        }
        let Ok(entries) = fs::read_dir(&path) else {
            skipped += 1;
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if ignore(&name) && !(name.starts_with("build-") && entry.path().join(".git").exists())
            {
                continue;
            }
            if entry
                .file_type()
                .is_ok_and(|t| t.is_dir() && !t.is_symlink())
            {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if entry
                        .metadata()
                        .is_ok_and(|m| m.file_attributes() & 0x400 != 0)
                    {
                        continue;
                    }
                }
                stack.push((entry.path(), depth + 1));
            }
        }
    }
    out.sort();
    (out, skipped)
}

pub fn inspect(path: &Path) -> Result<Local> {
    inspect_git(path, true)
}

pub(crate) fn inspect_git(path: &Path, worktree: bool) -> Result<Local> {
    let git = Repository::open(path)?;
    let mut out = Local {
        path: path.to_path_buf(),
        git_dir: git.path().to_path_buf(),
        ..Default::default()
    };
    out.origin = git
        .find_remote("origin")
        .ok()
        .and_then(|r| r.url().and_then(github_origin));
    if let Ok(head) = git.head() {
        out.branch = if head.is_branch() {
            head.shorthand().unwrap_or("").into()
        } else {
            "(detached HEAD)".into()
        };
    }
    // Never run fetch here. Read both loose and packed origin refs and
    // ignore symbolic aliases such as refs/remotes/origin/HEAD.
    for reference in git.references_glob("refs/remotes/origin/*")? {
        let r = reference?;
        if let (Some(name), Some(oid)) = (
            r.name()
                .and_then(|n| n.strip_prefix("refs/remotes/origin/")),
            r.target(),
        ) && name != "HEAD"
        {
            out.tracking.insert(name.to_owned(), oid.to_string());
        }
    }
    for branch in git.branches(Some(BranchType::Local))? {
        let (b, _) = branch?;
        if let (Ok(Some(name)), Some(oid)) = (b.name(), b.get().target()) {
            out.heads.insert(name.into(), oid.to_string());
            if let Ok(commit) = git.find_commit(oid) {
                let at = commit.time().seconds();
                if at > out.updated || (at == out.updated && name == out.branch) {
                    out.updated = at;
                    out.newest_branch = name.into();
                }
            }
        }
    }
    if !worktree {
        return Ok(out);
    }
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(false)
        .exclude_submodules(true)
        .update_index(false);
    out.modified = git
        .statuses(Some(&mut opts))
        .ok()
        .map(|statuses| statuses.len());
    Ok(out)
}

pub fn compare(path: &Path, heads: &[(String, String, String)]) -> Result<HashMap<String, State>> {
    let git = Repository::open(path)?;
    let mut result = HashMap::new();
    for (name, local, remote) in heads {
        if let Ok((a, b)) = git.graph_ahead_behind(Oid::from_str(local)?, Oid::from_str(remote)?) {
            result.insert(name.clone(), State::Delta(a, b));
        }
    }
    Ok(result)
}

/// Match a first-parent diff for merges. Only a genuine root has an empty base.
pub fn line_stats(repo: &Repository, id: &str) -> Result<LineStats> {
    let commit = repo.find_commit(Oid::from_str(id)?)?;
    let tree = commit.tree()?;
    let base = if commit.parent_count() > 0 {
        Some(commit.parent(0)?.tree()?)
    } else {
        // libgit2 can hide the parents of a shallow boundary commit.
        ensure!(
            !commit
                .raw_header_bytes()
                .split(|b| *b == b'\n')
                .any(|line| line.starts_with(b"parent ")),
            "Missing parent tree"
        );
        None
    };
    let mut diff = repo.diff_tree_to_tree(base.as_ref(), Some(&tree), None)?;
    if base.is_some() && diff.deltas().any(|d| d.status() == git2::Delta::Deleted) {
        diff.find_similar(Some(
            git2::DiffFindOptions::new().renames(true).rename_limit(200),
        ))?;
    }
    let stats = diff.stats()?;
    Ok(LineStats::Known {
        added: stats.insertions() as u64,
        removed: stats.deletions() as u64,
    })
}

pub fn history(path: &Path, id: &str) -> Result<Vec<Commit>> {
    let repo = Repository::open(path)?;
    history_in(&repo, id, 80)
}
pub fn history_in(repo: &Repository, id: &str, limit: usize) -> Result<Vec<Commit>> {
    HistoryReader::new(repo, false)?.read(id, limit, || true)
}

/// Keep libgit2's parsed commit graph and decoded summaries for just one
/// loader job. Most refs share a long prefix of the same Git history.
pub(crate) struct HistoryReader<'a> {
    repo: &'a Repository,
    walk: git2::Revwalk<'a>,
    cache: Option<HashMap<Oid, Commit>>,
}
impl<'a> HistoryReader<'a> {
    pub fn new(repo: &'a Repository, shared: bool) -> Result<Self> {
        Ok(Self {
            repo,
            walk: repo.revwalk()?,
            cache: shared.then(HashMap::new),
        })
    }

    pub fn read(
        &mut self,
        id: &str,
        limit: usize,
        active: impl Fn() -> bool,
    ) -> Result<Vec<Commit>> {
        // Reset traversal marks, including sort mode, but reuse the walker.
        self.walk.reset()?;
        self.walk.set_sorting(git2::Sort::TIME)?;
        self.walk.push(Oid::from_str(id)?)?;
        let mut rows = Vec::with_capacity(limit.min(512));
        for oid in self.walk.by_ref().take(limit) {
            if rows.len().is_multiple_of(64) && !active() {
                break;
            }
            let oid = oid?;
            if let Some(c) = self.cache.as_ref().and_then(|cache| cache.get(&oid)) {
                rows.push(c.clone());
                continue;
            }
            let c = self.repo.find_commit(oid)?;
            let info = Commit {
                lines: LineStats::Pending,
                id: oid.to_string(),
                parents: c.parent_ids().map(|p| p.to_string()).collect(),
                title: c.summary().unwrap_or_default().into(),
                author: c.author().name().unwrap_or_default().into(),
                at: c.time().seconds(),
            };
            if let Some(cache) = &mut self.cache {
                cache.insert(oid, info.clone());
            }
            rows.push(info);
        }
        Ok(rows)
    }
}

pub fn create_branch(path: &Path, name: &str, from: &str) -> Result<()> {
    ensure!(
        git2::Branch::name_is_valid(name)? && !name.is_empty() && !name.starts_with('-'),
        tr!("Invalid branch name", "Nom de branche invalide")
    );
    let repo = Repository::open(path)?;
    let commit = repo.find_commit(Oid::from_str(from)?).context(tr!(
        "Starting commit not found",
        "Commit de départ introuvable"
    ))?;
    repo.branch(name, &commit, false).context(tr!(
        "Could not create the branch. Check the name and permissions.",
        "Création impossible, vérifiez le nom et les droits"
    ))?;
    Ok(())
}
