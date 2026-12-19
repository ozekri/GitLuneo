use crate::ops::{self, Head};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Editor {
    #[default]
    Cursor,
    Code,
}
impl Editor {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cursor => "Cursor",
            Self::Code => "VS Code",
        }
    }
    pub fn find(self) -> Option<PathBuf> {
        let (app, exe) = match self {
            Self::Cursor => ("Cursor", "Cursor.exe"),
            Self::Code => ("Microsoft VS Code", "Code.exe"),
        };
        let mut candidates = vec![];
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(PathBuf::from(dir).join("Programs").join(app).join(exe));
        }
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var) {
                candidates.push(PathBuf::from(dir).join(app).join(exe));
            }
        }
        // The PATH shims (code.cmd/cursor.cmd) are shell scripts. Locate
        // their application binaries and pass the project as one argument.
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path).filter(|p| p.is_absolute()) {
                for parent in dir.ancestors().take(4) {
                    if parent
                        .file_name()
                        .is_some_and(|s| s.eq_ignore_ascii_case(app))
                    {
                        candidates.push(parent.join(exe));
                    }
                }
            }
        }
        candidates.into_iter().find(|p| p.is_file())
    }
    pub fn open(self, path: &Path) -> Result<()> {
        ensure!(
            path.is_absolute() && path.is_dir(),
            "Le dossier du dépôt est introuvable."
        );
        let Some(exe) = self.find() else {
            bail!(
                "{} introuvable. Ajoutez son dossier bin au PATH.",
                self.label()
            );
        };
        Command::new(&exe)
            .current_dir(exe.parent().context("Dossier IDE introuvable")?)
            .arg("--new-window")
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("Ouverture de l’IDE impossible")?;
        Ok(())
    }
}

pub fn clone_for_editor(account: &str, repo: &str, head: &Head, parent: &Path) -> Result<PathBuf> {
    ops::valid_repo(repo)?;
    ops::valid_branch(&head.name)?;
    let name = repo.split_once('/').context("Nom incomplet")?.1;
    let folder = parent.join(name);
    ensure!(
        parent.is_absolute() && parent.is_dir(),
        "Dossier de destination invalide"
    );
    ensure!(
        !folder.try_exists()?,
        "Un dossier du même nom existe déjà. Choisissez un autre emplacement."
    );
    let url = format!("https://github.com/{repo}.git");
    let temp = tempfile::tempdir()?;
    git2::Repository::init_bare(temp.path())?;
    ops::verify_url(temp.path(), &url, repo)?;
    let dest = folder.to_str().context("Chemin invalide")?;
    ops::github_git(
        account,
        temp.path(),
        &[
            "clone",
            "--single-branch",
            "--branch",
            &head.name,
            "--",
            &url,
            dest,
        ],
    )?;
    ops::check_local(&folder,head).context("Le clone a abouti, mais GitHub a changé entre-temps. Vérifiez le dossier avant de l’ouvrir.")?;
    Ok(folder)
}
