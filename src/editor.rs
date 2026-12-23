use crate::ops::{self, Head};
use anyhow::{Context, Result, ensure};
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
    /// Resolve before changing branches or cloning, then launch that exact binary.
    pub fn resolve(self) -> Result<InstalledEditor> {
        self.find().map(InstalledEditor).with_context(|| {
            tr_format!(
                "{} not found. Check your PATH.",
                "{} est introuvable. Vérifiez le PATH.",
                self.label()
            )
        })
    }
}

pub struct InstalledEditor(PathBuf);

impl InstalledEditor {
    pub fn open(self, path: &Path) -> Result<()> {
        ensure!(
            path.is_absolute() && path.is_dir(),
            tr!(
                "Can't find the repository folder.",
                "Le dossier du dépôt est introuvable."
            )
        );
        let exe = self.0;
        Command::new(&exe)
            .current_dir(
                exe.parent()
                    .context(tr!("IDE folder not found", "Dossier IDE introuvable"))?,
            )
            .arg("--new-window")
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context(tr!(
                "Could not open the IDE",
                "Ouverture de l’IDE impossible"
            ))?;
        Ok(())
    }
}

pub fn clone_for_editor(account: &str, repo: &str, head: &Head, parent: &Path) -> Result<PathBuf> {
    ops::valid_repo(repo)?;
    ops::valid_branch(&head.name)?;
    let name = repo
        .split_once('/')
        .context(tr!("Incomplete name", "Nom incomplet"))?
        .1;
    let folder = parent.join(name);
    ensure!(
        parent.is_absolute() && parent.is_dir(),
        tr!(
            "Invalid destination folder",
            "Dossier de destination invalide"
        )
    );
    ensure!(
        !folder.try_exists()?,
        tr!(
            "A folder with that name already exists. Choose another location.",
            "Un dossier du même nom existe déjà. Choisissez un autre emplacement."
        )
    );
    let url = format!("https://github.com/{repo}.git");
    let temp = tempfile::tempdir()?;
    git2::Repository::init_bare(temp.path())?;
    ops::verify_url(temp.path(), &url, repo)?;
    let dest = folder
        .to_str()
        .context(tr!("Invalid path", "Chemin invalide"))?;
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
    ops::check_local(&folder,head).context(tr!("The clone succeeded, but the branch changed on GitHub. Check the folder before opening it.", "Le clone a abouti, mais GitHub a changé entre-temps. Vérifiez le dossier avant de l’ouvrir."))?;
    Ok(folder)
}
