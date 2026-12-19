//! Explicit, reviewed operations. A plan captures the identifiers shown at
//! confirmation time; we do not resolve a moving source again as we write.
use crate::{github::Api, local::github_origin};
use anyhow::{Context, Result, bail, ensure};
use std::{
    path::{Path, PathBuf},
    process::{Output, Stdio},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub name: String,
    pub oid: String,
}
impl Head {
    pub fn new(name: &str, oid: &str) -> Self {
        Self {
            name: name.into(),
            oid: oid.into(),
        }
    }
    fn validate(&self) -> Result<()> {
        valid_branch(&self.name)?;
        ensure!(
            self.oid.len() == 40 && self.oid.bytes().all(|c| c.is_ascii_hexdigit()),
            tr!("Invalid Git object ID", "Identifiant Git invalide")
        );
        Ok(())
    }
    fn reference(&self) -> String {
        format!("refs/heads/{}", self.name)
    }
}
pub fn valid_branch(name: &str) -> Result<()> {
    ensure!(
        !name.starts_with('-') && name != "HEAD" && git2::Branch::name_is_valid(name)?,
        tr!("Invalid branch", "Branche invalide")
    );
    Ok(())
}
pub fn valid_repo(repo: &str) -> Result<()> {
    ensure!(
        github_origin(&format!("https://github.com/{repo}.git")).as_deref() == Some(repo),
        tr!("Invalid GitHub repository", "Dépôt GitHub invalide")
    );
    Ok(())
}

#[derive(Clone, Debug)]
pub enum Action {
    Push { previous: Option<String> },
    MergeLocal { current: Head, into: Head },
    MergeGitHub { into: Head },
    DeleteLocal,
    DeleteGitHub,
    Switch { current: Head },
}
impl Action {
    pub fn remote(&self) -> bool {
        matches!(
            self,
            Self::Push { .. } | Self::MergeGitHub { .. } | Self::DeleteGitHub
        )
    }
    pub fn deletion(&self) -> bool {
        matches!(self, Self::DeleteLocal | Self::DeleteGitHub)
    }
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Push { .. } => tr!("Push to GitHub", "Pousser sur GitHub"),
            Self::MergeLocal { .. } => tr!("Merge locally", "Fusionner sur ce PC"),
            Self::MergeGitHub { .. } => tr!("Merge on GitHub", "Fusionner sur GitHub"),
            Self::DeleteLocal => tr!("Delete locally", "Supprimer sur ce PC"),
            Self::DeleteGitHub => tr!("Delete on GitHub", "Supprimer sur GitHub"),
            Self::Switch { .. } => tr!("Switch branch", "Changer de branche"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub directory: Option<PathBuf>,
    pub repo: Option<String>,
    pub default: String,
    pub source: Head,
    pub action: Action,
}
impl Plan {
    pub fn execute(&self, account: &str) -> Result<String> {
        self.source.validate()?;
        let source = &self.source;
        if self.action.deletion() {
            ensure!(
                source.name != self.default && !matches!(source.name.as_str(), "master" | "main"),
                tr!("Protected default branch", "Branche principale protégée")
            );
        }
        let repo = self.repo.as_deref().unwrap_or_default();
        if self.action.remote() {
            valid_repo(repo)?;
            crate::auth::load(account)?.require_write()?;
        }
        if let Action::MergeGitHub { into } = &self.action {
            into.validate()?;
            ensure!(
                into.name != source.name,
                tr!(
                    "Select two different branches",
                    "Sélectionnez deux branches distinctes"
                )
            );
            return Api::new(account)?.merge_remote(repo, source, into);
        }
        if matches!(self.action, Action::DeleteGitHub) {
            // Even a cloud-only repository can use Git's atomic compare-and-delete.
            // No checkout or object download is required.
            let temp = tempfile::tempdir()?;
            git2::Repository::init_bare(temp.path())?;
            let url = format!("https://github.com/{repo}.git");
            verify_url(temp.path(), &url, repo)?;
            delete_remote(account, temp.path(), &url, source)?;
            return Ok(tr_format!(
                "Deleted “{}” on GitHub",
                "« {} » supprimée sur GitHub",
                source.name
            ));
        }
        let path = self
            .directory
            .as_deref()
            .context(tr!("Local copy unavailable", "Copie locale indisponible"))?;
        verify_folder(path)?;
        check_local(path, source)?;
        match &self.action {
            Action::Push { previous } => {
                let urls = git(path, &["remote", "get-url", "--push", "--all", "origin"])?;
                ensure!(
                    urls.lines().count() == 1
                        && github_origin(&urls).is_some_and(|s| s.eq_ignore_ascii_case(repo)),
                    tr!(
                        "The push destination for origin changed or is ambiguous. Check your Git configuration.",
                        "La destination de push d’origin a changé ou est ambiguë. Vérifiez la configuration Git."
                    )
                );
                // Use a single canonical receiver, independent of default push refspecs.
                let url = format!("https://github.com/{repo}.git");
                verify_url(path, &url, repo)?;
                push(account, path, &url, source, previous.as_deref())?;
                Ok(tr_format!(
                    "Pushed “{}” to GitHub",
                    "« {} » publiée sur GitHub",
                    source.name
                ))
            }
            Action::MergeLocal { current, into } => {
                into.validate()?;
                current.validate()?;
                ensure!(
                    source.name != into.name,
                    tr!(
                        "Select two different branches",
                        "Sélectionnez deux branches distinctes"
                    )
                );
                check_active(path, current)?;
                check_local(path, into)?;
                clean(path)?;
                ensure!(
                    !ancestor(path, &source.oid, &into.oid)?,
                    tr!(
                        "These commits are already merged.",
                        "Ces commits sont déjà intégrés."
                    )
                );
                let tree = run(
                    path,
                    &[
                        "merge-tree",
                        "--write-tree",
                        "--quiet",
                        &into.oid,
                        &source.oid,
                    ],
                )?;
                if tree.status.code() == Some(1) {
                    bail!(tr!(
                        "Conflict detected. Merge stopped before changing any files.",
                        "Conflit détecté. Fusion interrompue avant modification des fichiers."
                    ))
                }
                ensure!(
                    tree.status.success(),
                    tr!(
                        "Could not preview the merge. Check the history and your version of Git.",
                        "Simulation de fusion impossible. Vérifiez les historiques et votre version de Git."
                    )
                );
                check_active(path, current)?;
                check_local(path, into)?;
                check_local(path, source)?;
                clean(path)?;
                let switching = current.name != into.name;
                if switching {
                    git(
                        path,
                        &[
                            "checkout",
                            "--no-overwrite-ignore",
                            "--no-guess",
                            &into.name,
                            "--",
                        ],
                    )?;
                }
                let finish = || -> Result<()> {
                    check_active(path, into)?;
                    check_local(path, source)?;
                    clean(path)?;
                    let title = format!("Merge branch '{}' into {}", source.name, into.name);
                    git(
                        path,
                        &[
                            "merge",
                            "--ff",
                            "--no-autostash",
                            "--no-edit",
                            "--no-overwrite-ignore",
                            "-m",
                            &title,
                            "--",
                            &source.oid,
                        ],
                    )?;
                    Ok(())
                };
                if let Err(e) = finish() {
                    if switching {
                        tr_bail!(
                            "Switched to “{}”. Check the folder before continuing. {e}",
                            "« {} » a été activée. Vérifiez le dossier avant de continuer. {e}",
                            into.name
                        );
                    }
                    return Err(e);
                }
                Ok(tr_format!(
                    "Merged “{}” into “{}” locally",
                    "« {} » intégrée dans « {} » sur ce PC",
                    source.name,
                    into.name
                ))
            }
            Action::DeleteLocal => {
                ensure!(
                    git(path, &["symbolic-ref", "--quiet", "HEAD"])? != source.reference(),
                    tr!(
                        "Cannot delete the current branch.",
                        "La branche active ne peut pas être supprimée."
                    )
                );
                ensure!(
                    ancestor(path, &source.oid, "HEAD")?,
                    tr!(
                        "This branch contains commits missing from the current branch. Merge them first.",
                        "La branche a des commits non fusionnés dans la branche active. Fusionnez-les d’abord."
                    )
                );
                check_local(path, source)?;
                // Git also refuses branches active in other worktrees and
                // branches not merged into their configured upstream.
                git(path, &["branch", "--delete", "--", &source.name])?;
                Ok(tr_format!(
                    "Deleted “{}” locally",
                    "« {} » supprimée sur ce PC",
                    source.name
                ))
            }
            Action::Switch { current } => {
                current.validate()?;
                check_active(path, current)?;
                clean(path)?;
                git(
                    path,
                    &[
                        "checkout",
                        "--no-overwrite-ignore",
                        "--no-guess",
                        &source.name,
                        "--",
                    ],
                )?;
                check_active(path, source)?;
                Ok(tr_format!(
                    "Current branch: {}",
                    "Branche active : {}",
                    source.name
                ))
            }
            _ => unreachable!(),
        }
    }
}

fn verify_folder(path: &Path) -> Result<()> {
    let git = git2::Repository::open(path)?;
    let wd = git.workdir().context(tr!(
        "Repository has no working tree",
        "Dépôt sans copie de travail"
    ))?;
    ensure!(
        wd.canonicalize()? == path.canonicalize()?,
        tr!(
            "The folder no longer matches the selected copy",
            "Le dossier ne correspond plus à la copie sélectionnée"
        )
    );
    ensure!(
        git.state() == git2::RepositoryState::Clean,
        tr!(
            "A Git operation is in progress. Finish it in your IDE.",
            "Une opération Git est déjà en cours. Terminez-la dans votre IDE."
        )
    );
    Ok(())
}
pub fn check_local(path: &Path, head: &Head) -> Result<()> {
    head.validate()?;
    ensure!(
        git(path, &["rev-parse", "--verify", &head.reference()])? == head.oid,
        tr!(
            "This branch changed. Refresh and try again.",
            "Cette branche a changé. Actualisez et recommencez."
        )
    );
    Ok(())
}
fn check_active(path: &Path, head: &Head) -> Result<()> {
    check_local(path, head)?;
    ensure!(
        git(path, &["symbolic-ref", "--quiet", "HEAD"])? == head.reference(),
        tr!(
            "The current branch changed. Refresh before continuing.",
            "La branche active a changé. Actualisez avant de continuer."
        )
    );
    Ok(())
}
fn clean(path: &Path) -> Result<()> {
    ensure!(
        git(
            path,
            &[
                "status",
                "--porcelain=v1",
                "--untracked-files=normal",
                "--ignore-submodules=none"
            ]
        )?
        .is_empty(),
        tr!(
            "There are local changes. Commit or stash them before continuing.",
            "Des modifications locales sont présentes. Enregistrez-les dans Git ou mettez-les de côté avant de continuer."
        )
    );
    Ok(())
}
fn ancestor(path: &Path, from: &str, to: &str) -> Result<bool> {
    let out = run(path, &["merge-base", "--is-ancestor", from, to])?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => bail!(tr!(
            "Cannot compare branches. Fetch remote commits first.",
            "Comparaison impossible. Récupérez d’abord les commits distants."
        )),
    }
}
pub(crate) fn verify_url(path: &Path, url: &str, expected: &str) -> Result<()> {
    let effective = git(path, &["ls-remote", "--get-url", url])?;
    ensure!(
        github_origin(&effective).is_some_and(|r| r.eq_ignore_ascii_case(expected))
            && effective == url,
        tr!(
            "Git configuration redirects the remote URL. Operation stopped.",
            "La configuration Git redirige l’adresse distante. Opération arrêtée."
        )
    );
    // ls-remote resolves insteadOf but not pushInsteadOf. Check the effective
    // push URL separately, including any inherited system/global configuration.
    let generated = format!("gitluneo-check-{}", std::process::id());
    let setting = format!("remote.{generated}.url={url}");
    // A remote injected with -c is listed by remote -v, but some versions
    // of Git do not consider it a persisted remote for remote get-url.
    let listing = git(path, &["-c", &setting, "remote", "-v"])?;
    let mut pushes = listing
        .lines()
        .filter_map(|s| s.split_once('\t'))
        .filter(|(name, _)| *name == generated)
        .filter_map(|(_, item)| item.strip_suffix(" (push)"));
    ensure!(
        pushes.next() == Some(url) && pushes.next().is_none(),
        tr!(
            "Git configuration redirects pushes. Operation stopped.",
            "La configuration Git redirige les envois. Opération arrêtée."
        )
    );
    Ok(())
}

pub(crate) fn github_git(account: &str, path: &Path, args: &[&str]) -> Result<String> {
    let Some((cmd, rest)) = args.split_first() else {
        bail!(tr!("Missing Git command", "Commande Git manquante"))
    };
    ensure!(
        matches!(*cmd, "push" | "clone" | "ls-remote"),
        tr!("Unknown Git command", "Commande Git inconnue")
    );
    let url = rest
        .windows(2)
        .find(|a| a[0] == "--")
        .context(tr!("Missing GitHub URL", "Adresse GitHub manquante"))?[1];
    // The local bare-repository regression tests never use the Windows vault.
    #[cfg(test)]
    if Path::new(url).is_absolute() && Path::new(url).is_dir() {
        return git(path, args);
    }
    let repo = url
        .strip_prefix("https://github.com/")
        .and_then(|u| u.strip_suffix(".git"))
        .context(tr!("Invalid GitHub URL", "Adresse GitHub invalide"))?;
    valid_repo(repo)?;
    let grant = crate::auth::load(account)?;
    if *cmd == "push" {
        grant.require_write()?;
    }
    let mut command = git_command(path)?;
    authenticated(&mut command, url, &grant);
    result(
        command
            .args(args)
            .output()
            .context(tr!("Git unavailable", "Git indisponible"))?,
    )
}

// Only the Git child receives this URL-scoped HTTP header. Never put the
// token in a stored remote, argv, a credential helper or an on-disk config.
fn authenticated(c: &mut std::process::Command, url: &str, grant: &crate::auth::Grant) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let encoded = STANDARD.encode(format!("x-access-token:{}", grant.token));
    for (name, _) in std::env::vars_os() {
        let key = name.to_string_lossy().to_ascii_uppercase();
        if key.starts_with("GIT_TRACE")
            || key.starts_with("GIT_CONFIG_")
            || matches!(
                key.as_str(),
                "GIT_CURL_VERBOSE" | "GIT_ASKPASS" | "SSH_ASKPASS" | "GIT_SSL_NO_VERIFY"
            )
        {
            c.env_remove(name);
        }
    }
    c.env("GITLUNEO_HTTP", format!("Authorization: Basic {encoded}"))
        .env("GIT_ASKPASS", "")
        .env("GIT_TRACE_REDACT", "1")
        .args([
            "-c",
            "credential.helper=",
            "-c",
            "credential.interactive=false",
            "-c",
            "http.extraHeader=",
            "-c",
            "http.sslVerify=true",
        ])
        .arg("-c")
        .arg(format!("http.{url}.extraHeader="))
        .arg(format!("--config-env=http.{url}.extraHeader=GITLUNEO_HTTP"));
}
fn advertised(
    account: &str,
    path: &Path,
    url: &str,
    head: &Head,
) -> Result<(Option<String>, bool)> {
    let reference = head.reference();
    let lines = github_git(
        account,
        path,
        &["ls-remote", "--symref", "--", url, "HEAD", &reference],
    )?;
    let mut branch = None;
    let mut default = None;
    for line in lines.lines() {
        if let Some((value, name)) = line.split_once('\t') {
            if name == reference {
                branch = Some(value.to_owned());
            }
            if name == "HEAD"
                && let Some(s) = value.strip_prefix("ref: ")
            {
                default = Some(s);
            }
        }
    }
    Ok((branch, default.is_none_or(|d| d == reference)))
}
fn delete_remote(account: &str, path: &Path, url: &str, head: &Head) -> Result<()> {
    let (live, protected) = advertised(account, path, url, head)?;
    ensure!(
        !protected,
        tr!(
            "The default branch is protected or could not be determined.",
            "Branche par défaut protégée ou impossible à déterminer."
        )
    );
    ensure!(
        live.as_deref() == Some(&head.oid),
        tr!(
            "The remote branch moved or no longer exists. Refresh and try again.",
            "La branche distante a bougé ou n’existe plus. Actualisez."
        )
    );
    let reference = head.reference();
    let lease = format!("--force-with-lease={reference}:{}", head.oid);
    github_git(
        account,
        path,
        &[
            "push",
            "--porcelain",
            "--no-follow-tags",
            "--recurse-submodules=no",
            &lease,
            "--",
            url,
            &format!(":{reference}"),
        ],
    )?;
    Ok(())
}
fn push(account: &str, path: &Path, url: &str, head: &Head, previous: Option<&str>) -> Result<()> {
    let (live, _) = advertised(account, path, url, head)?;
    ensure!(
        live.as_deref() == previous,
        tr!(
            "The remote branch changed. Refresh before pushing.",
            "La branche distante a changé. Actualisez avant de pousser."
        )
    );
    if let Some(remote) = live {
        ensure!(
            remote != head.oid,
            tr!(
                "This branch is already in sync.",
                "La branche est déjà synchronisée."
            )
        );
        ensure!(
            ancestor(path, &remote, &head.oid)?,
            tr!(
                "This push would overwrite commits. Integrate changes from GitHub first.",
                "Le push écraserait des commits. Intégrez les changements de GitHub d’abord."
            )
        );
    }
    check_local(path, head)?;
    let spec = format!("{}:{}", head.oid, head.reference());
    github_git(
        account,
        path,
        &[
            "push",
            "--porcelain",
            "--no-follow-tags",
            "--recurse-submodules=no",
            "--",
            url,
            &spec,
        ],
    )?;
    Ok(())
}

fn run(path: &Path, args: &[&str]) -> Result<Output> {
    git_command(path)?.args(args).output().context(tr!(
        "Could not start Git for Windows",
        "Impossible de lancer Git pour Windows"
    ))
}

fn git_command(path: &Path) -> Result<std::process::Command> {
    let mut c = crate::git_cmd::command()?;
    c.current_dir(path)
        .stdin(Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0");
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_NAMESPACE",
    ] {
        c.env_remove(var);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.args([
        "-c",
        "color.ui=false",
        "-c",
        "push.recurseSubmodules=no",
        "-c",
        "http.followRedirects=false",
        "-c",
        "http.lowSpeedLimit=100",
        "-c",
        "http.lowSpeedTime=45",
    ]);
    Ok(c)
}

pub fn git(path: &Path, args: &[&str]) -> Result<String> {
    result(run(path, args)?)
}
fn result(output: Output) -> Result<String> {
    if !output.status.success() {
        // Git errors may echo a credential-bearing URL. Never return raw stderr.
        let error = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
        let msg = if error.contains("authentication")
            || error.contains("access denied")
            || error.contains("permission")
        {
            tr!(
                "Access denied. Check your Git credentials and repository permissions.",
                "Accès refusé. Vérifiez votre connexion Git et les droits sur ce dépôt."
            )
        } else if error.contains("protected")
            || error.contains("repository rule")
            || error.contains("gh013")
        {
            tr!(
                "Repository protection rules blocked the operation.",
                "L’opération est refusée par les règles de protection du dépôt."
            )
        } else if error.contains("non-fast-forward")
            || error.contains("stale info")
            || error.contains("rejected")
        {
            tr!(
                "Push rejected. Check branch protection rules and refresh the repository.",
                "Push refusé. Vérifiez les protections de branche et actualisez le dépôt."
            )
        } else if error.contains("conflict") || error.contains("overwritten") {
            tr!(
                "Conflict or files to preserve. Check Git status in your IDE.",
                "Conflit ou fichiers à préserver. Vérifiez l’état de Git dans l’IDE."
            )
        } else if error.contains("resolve host") || error.contains("connect to") {
            tr!(
                "Could not connect to GitHub. Check your network.",
                "Connexion à GitHub impossible. Vérifiez le réseau."
            )
        } else if error.contains("worktree") || error.contains("checked out") {
            tr!(
                "This branch is checked out in another working tree.",
                "Cette branche est déjà utilisée dans une autre copie de travail."
            )
        } else if error.contains("not fully merged") {
            tr!(
                "Git refused to delete the branch because it contains unmerged commits.",
                "Git a refusé la suppression : des commits restent à fusionner."
            )
        } else {
            tr!(
                "Git refused the operation. Check the branch, permissions and repository status in your IDE.",
                "Git a refusé l’opération. Vérifiez la branche, les droits et l’état du dépôt dans l’IDE."
            )
        };
        bail!("{msg}")
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;
    fn setup(root: &Path) -> Result<PathBuf> {
        let wd = root.join("local workspace");
        fs::create_dir_all(&wd)?;
        git(&wd, &["init", "--initial-branch=main"])?;
        for (key, value) in [
            ("user.email", "test@example.org"),
            ("user.name", "Test"),
            ("commit.gpgSign", "false"),
            ("core.hooksPath", "disabled"),
        ] {
            git(&wd, &["config", "--local", key, value])?;
        }
        commit(&wd, "a", "base")?;
        Ok(wd)
    }
    fn commit(path: &Path, file: &str, data: &str) -> Result<()> {
        fs::write(path.join(file), data)?;
        git(path, &["add", "--", file])?;
        git(path, &["commit", "-m", data])?;
        Ok(())
    }
    fn head(path: &Path, name: &str) -> Head {
        Head::new(name, &git(path, &["rev-parse", "--verify", name]).unwrap())
    }
    fn plan(path: &Path, source: &Head, action: Action) -> Plan {
        Plan {
            directory: Some(path.into()),
            repo: None,
            source: source.clone(),
            default: "main".into(),
            action,
        }
    }
    #[test]
    fn refuses_redirected_push_and_unexpected_repository_names() -> Result<()> {
        for name in [
            "-r",
            "HEAD",
            "not a branch",
            "feature..gone",
            "refs/@{1}",
            "",
        ] {
            assert!(valid_branch(name).is_err());
        }
        for name in [
            "../repo",
            "me/../../other",
            "org/project?token=example",
            "me/repo/extra",
        ] {
            assert!(valid_repo(name).is_err());
        }
        let tmp = tempdir()?;
        let path = setup(tmp.path())?;
        let url = "https://github.com/demo/check.git";
        verify_url(&path, url, "demo/check")?;
        git(
            &path,
            &[
                "config",
                "--local",
                "url.https://example.invalid/.pushInsteadOf",
                "https://github.com/",
            ],
        )?;
        assert!(verify_url(&path, url, "demo/check").is_err());
        Ok(())
    }
    #[test]
    fn protects_default_and_other_checked_out_worktrees() -> Result<()> {
        let tmp = tempdir()?;
        let path = setup(tmp.path())?;
        git(&path, &["branch", "trunk"])?;
        let branch = head(&path, "trunk");
        let mut remove = plan(&path, &branch, Action::DeleteLocal);
        remove.default = "trunk".into();
        assert!(remove.execute("").is_err());
        remove.default = "main".into();
        let other = tmp.path().join("another checkout");
        git(
            &path,
            &["worktree", "add", other.to_str().unwrap(), "trunk"],
        )?;
        assert!(remove.execute("").is_err());
        check_local(&path, &branch)?;
        check_active(&other, &branch)?;
        Ok(())
    }
    #[test]
    fn fast_forward_is_supported_and_untracked_files_block_switch() -> Result<()> {
        let tmp = tempdir()?;
        let path = setup(tmp.path())?;
        git(&path, &["checkout", "-b", "topic"])?;
        commit(&path, "delta", "next")?;
        let topic = head(&path, "topic");
        let main = head(&path, "main");
        let switch = plan(
            &path,
            &main,
            Action::Switch {
                current: topic.clone(),
            },
        );
        fs::write(path.join("personal"), "not committed")?;
        assert!(switch.execute("").is_err());
        check_active(&path, &topic)?;
        assert_eq!(fs::read_to_string(path.join("personal"))?, "not committed");
        fs::remove_file(path.join("personal"))?;
        switch.execute("")?;
        plan(
            &path,
            &topic,
            Action::MergeLocal {
                current: main.clone(),
                into: main,
            },
        )
        .execute("")?;
        assert_eq!(head(&path, "main").oid, topic.oid);
        Ok(())
    }
    #[test]
    fn auth_is_ephemeral_and_scoped_to_one_repository() -> Result<()> {
        let dir = tempdir()?;
        let grant = crate::auth::Grant::new(&format!("github_pat_{}", "a".repeat(55)), false)?;
        let mut c = git_command(dir.path())?;
        let url = "https://github.com/demo/project.git";
        authenticated(&mut c, url, &grant);
        assert!(
            c.get_args()
                .all(|arg| !arg.to_string_lossy().contains(&grant.token))
        );
        let out = c
            .args(["config", "--get-urlmatch", "http.extraHeader", url])
            .output()?;
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("Authorization: Basic "));
        let mut c = git_command(dir.path())?;
        authenticated(&mut c, url, &grant);
        let out = c
            .args([
                "config",
                "--get-urlmatch",
                "http.extraHeader",
                "https://github.com/demo/other.git",
            ])
            .output()?;
        assert!(!String::from_utf8_lossy(&out.stdout).contains("Authorization: Basic "));
        Ok(())
    }
    #[test]
    fn push_and_delete_against_disposable_bare_repo() -> Result<()> {
        let dir = tempdir()?;
        let path = setup(dir.path())?;
        let remote = dir.path().join("remote.git");
        let bare = git2::Repository::init_bare(&remote)?;
        bare.set_head("refs/heads/main")?;
        let url = remote.to_str().unwrap();
        let base = head(&path, "main");
        push("demo", &path, url, &base, None)?;
        assert!(delete_remote("demo", &path, url, &base).is_err());
        git(&path, &["checkout", "-b", "topic/one"])?;
        commit(&path, "b", "feature")?;
        let first = head(&path, "topic/one");
        push("demo", &path, url, &first, None)?;
        assert!(push("demo", &path, url, &first, None).is_err());
        commit(&path, "c", "next")?;
        let next = head(&path, "topic/one");
        push("demo", &path, url, &next, Some(&first.oid))?;
        assert!(delete_remote("demo", &path, url, &first).is_err());
        assert_eq!(
            advertised("demo", &path, url, &next)?.0.as_ref(),
            Some(&next.oid)
        );
        // A non-fast-forward source is never allowed.
        git(&path, &["checkout", "main"])?;
        git(&path, &["branch", "-f", "topic/one", "main"])?;
        assert!(
            push(
                "demo",
                &path,
                url,
                &head(&path, "topic/one"),
                Some(&next.oid)
            )
            .is_err()
        );
        let scratch = dir.path().join("empty.git");
        git2::Repository::init_bare(&scratch)?;
        delete_remote("demo", &scratch, url, &next)?;
        assert!(advertised("demo", &path, url, &next)?.0.is_none());
        Ok(())
    }
    #[test]
    fn merge_active_into_selected_target_only_switches_after_clean_preflight() -> Result<()> {
        let tmp = tempdir()?;
        let path = setup(tmp.path())?;
        let into = head(&path, "main");
        git(&path, &["checkout", "-b", "feature"])?;
        commit(&path, "b", "feature work")?;
        let src = head(&path, "feature");
        let p = plan(
            &path,
            &src,
            Action::MergeLocal {
                current: src.clone(),
                into,
            },
        );
        fs::write(path.join("a"), "dirty")?;
        assert!(p.execute("").is_err());
        check_active(&path, &src)?;
        fs::write(path.join("a"), "base")?;
        p.execute("")?;
        check_active(&path, &Head::new("main", &src.oid))?;
        Ok(())
    }
    #[test]
    fn merge_and_delete_only_when_integrated() -> Result<()> {
        let tmp = tempdir()?;
        let path = setup(tmp.path())?;
        git(&path, &["checkout", "-b", "feature/temoin"])?;
        commit(&path, "feature", "new file")?;
        let feature = head(&path, "feature/temoin");
        let remove = plan(&path, &feature, Action::DeleteLocal);
        assert!(remove.execute("").is_err());
        plan(
            &path,
            &head(&path, "main"),
            Action::Switch {
                current: feature.clone(),
            },
        )
        .execute("")?;
        let stale = plan(
            &path,
            &feature,
            Action::MergeLocal {
                current: head(&path, "main"),
                into: head(&path, "main"),
            },
        );
        commit(&path, "main-file", "another")?;
        assert!(stale.execute("").is_err());
        assert!(remove.execute("").is_err());
        let into = head(&path, "main");
        let merge = plan(
            &path,
            &feature,
            Action::MergeLocal {
                current: into.clone(),
                into: into.clone(),
            },
        );
        fs::write(path.join("a"), "dirty")?;
        assert!(merge.execute("").is_err());
        assert_eq!(fs::read_to_string(path.join("a"))?, "dirty");
        fs::write(path.join("a"), "base")?;
        merge.execute("")?;
        assert!(ancestor(&path, &feature.oid, "HEAD")?);
        assert!(ancestor(&path, &into.oid, "HEAD")?);
        assert_eq!(git(&path, &["rev-parse", "HEAD^2"])?, feature.oid);
        remove.execute("")?;
        assert!(check_local(&path, &feature).is_err());
        assert!(
            plan(&path, &head(&path, "main"), Action::DeleteLocal)
                .execute("")
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn conflict_leaves_head_and_working_tree_alone() -> Result<()> {
        let tmp = tempdir()?;
        let path = setup(tmp.path())?;
        git(&path, &["checkout", "-b", "conflicting"])?;
        commit(&path, "a", "incoming")?;
        let src = head(&path, "conflicting");
        git(&path, &["checkout", "main"])?;
        commit(&path, "a", "current")?;
        let into = head(&path, "main");
        let err = plan(
            &path,
            &src,
            Action::MergeLocal {
                current: into.clone(),
                into: into.clone(),
            },
        )
        .execute("")
        .unwrap_err();
        assert!(err.to_string().contains("Conflict"), "{err}");
        let err = plan(
            &path,
            &into,
            Action::MergeLocal {
                current: into.clone(),
                into: src,
            },
        )
        .execute("")
        .unwrap_err();
        assert!(err.to_string().contains("Conflict"), "{err}");
        check_active(&path, &into)?;
        clean(&path)?;
        assert_eq!(fs::read_to_string(path.join("a"))?, "current");
        assert!(!path.join(".git/MERGE_HEAD").exists());
        Ok(())
    }
}
