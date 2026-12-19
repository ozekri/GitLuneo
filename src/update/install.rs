//! The installed and portable editions contain the same four files. A temporary
//! copy of the running executable performs the swap only after the parent exits.
use super::*;
use std::{
    env, fs,
    fs::File,
    io::{self, Cursor},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{self, Command},
    ptr::null_mut,
    thread,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::{
        Registry::*,
        Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    },
};

const APP: &str = "GitLuneo.exe";
// The executable is committed last.
const PAYLOAD: [&str; 4] = ["LICENSE.txt", "README.txt", "THIRD-PARTY-NOTICES.txt", APP];
const HELPER: &str = "apply.exe";
const PREFIX: &str = ".gitluneo-update-";
const APPLY: &str = "--gitluneo-apply";
const RESUME: &str = "--gitluneo-resume";

fn pause() {
    thread::sleep(Duration::from_millis(100));
}

fn location() -> Result<PathBuf> {
    let path = env::current_exe()?;
    ensure!(
        path.file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case(APP)),
        tr!(
            "Run GitLuneo.exe from its original folder.",
            "Utilise GitLuneo.exe dans son dossier d’origine."
        )
    );
    Ok(path
        .parent()
        .context(tr!(
            "Installation folder not found.",
            "Dossier d’installation introuvable."
        ))?
        .to_owned())
}

fn regular(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0)
}

fn valid_name(s: &str) -> bool {
    s.strip_prefix(PREFIX)
        .is_some_and(|id| id.len() == 16 && id.bytes().all(|c| c.is_ascii_alphanumeric()))
}

// The normal application never blocks waiting for the worker. Dropping this
// ticket before approval prevents installation, even when the user closes the UI.
pub(super) struct Ticket {
    stage: Option<tempfile::TempDir>,
    worker: Option<process::Child>,
}
impl Ticket {
    pub fn approve(mut self) -> Result<()> {
        ensure!(
            self.worker.as_mut().unwrap().try_wait()?.is_none(),
            tr!(
                "Setup timed out. Try again.",
                "La préparation a expiré. Réessaie."
            )
        );
        fs::write(self.stage.as_ref().unwrap().path().join("go"), b"")?;
        // The restarted app owns the directory from here on.
        let _ = self.stage.take().unwrap().keep();
        Ok(())
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        if let Some(stage) = self.stage.take() {
            let _ = fs::write(stage.path().join("cancel"), b"");
            let mut worker = self.worker.take().unwrap();
            thread::spawn(move || {
                let _ = worker.wait();
                drop(stage);
            });
        }
    }
}
pub(super) fn prepare(offer: &Offer, bytes: &[u8]) -> Result<Ticket> {
    let dir = location()?;
    ensure!(
        PAYLOAD.iter().all(|f| regular(&dir.join(f))),
        tr!(
            "Extract the entire ZIP or reinstall GitLuneo before updating.",
            "Extrais le ZIP complet ou réinstalle GitLuneo avant la mise à jour."
        )
    );
    let stage = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(16)
        .tempdir_in(&dir)
        .context(tr!(
            "GitLuneo cannot write to its folder.",
            "Le dossier de GitLuneo n’est pas accessible en écriture."
        ))?;
    let path = stage.path();
    fs::write(path.join(ZIP), bytes)?;
    fs::write(path.join(MANIFEST), &offer.document)?;
    let helper = path.join(HELPER);
    fs::copy(env::current_exe()?, &helper)?;
    let mut child = Command::new(helper)
        .arg(APPLY)
        .arg(process::id().to_string())
        .creation_flags(0x08000000)
        .current_dir(&dir)
        .spawn()
        .context(tr!(
            "Could not start the update.",
            "Impossible de démarrer la mise à jour."
        ))?;
    for _ in 0..300 {
        if child.try_wait()?.is_some() {
            let why = fs::read_to_string(path.join("error")).unwrap_or_default();
            tr_bail!(
                "Could not prepare the update. {why}",
                "Préparation impossible. {why}"
            );
        }
        if path.join("ready").is_file() {
            return Ok(Ticket {
                stage: Some(stage),
                worker: Some(child),
            });
        }
        pause();
    }
    let _ = child.kill();
    let _ = child.wait();
    bail!(tr!(
        "Update preparation timed out.",
        "La préparation a pris trop de temps."
    ))
}

fn extract(archive: &[u8], dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive))?;
    ensure!(
        zip.len() == PAYLOAD.len(),
        tr!("Unexpected content.", "Contenu inattendu.")
    );
    for name in PAYLOAD {
        let entry = zip.by_name(name)?;
        let limit = if name == APP {
            64 * 1024 * 1024
        } else {
            8 * 1024 * 1024
        };
        let size = entry.size();
        ensure!(
            entry.is_file() && (1..=limit).contains(&size),
            tr!("Invalid file.", "Fichier invalide.")
        );
        let mut out = File::create_new(dest.join(name))?;
        let copied = io::copy(&mut entry.take(size + 1), &mut out)?;
        ensure!(
            copied == size,
            tr!("Truncated archive.", "Archive tronquée.")
        );
        out.sync_all()?;
    }
    Ok(())
}

fn authenticate(stage: &Path, dest: &Path) -> Result<String> {
    ensure!(
        fs::metadata(stage.join(MANIFEST))?.len() <= MAX_MANIFEST as u64,
        tr!("Signature too long.", "Signature trop longue.")
    );
    let offer = Offer::verify(fs::read(stage.join(MANIFEST))?, CURRENT, PUBLIC_KEY)?;
    ensure!(
        fs::metadata(stage.join(ZIP))?.len() == offer.size as u64,
        tr!("The archive has changed.", "Archive modifiée.")
    );
    let data = fs::read(stage.join(ZIP))?;
    offer.validate(&data)?;
    extract(&data, dest)?;
    Ok(offer.tag)
}

fn replace(src: &Path, dst: &Path) -> io::Result<()> {
    // Windows may keep a mapped image locked briefly after the process returns.
    for _ in 0..30 {
        match fs::rename(src, dst) {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => pause(),
            result => return result,
        }
    }
    fs::rename(src, dst)
}

// The caller retains backups if a rollback itself fails.
fn swap(dir: &Path, new: &Path, old: &Path, healthy: impl FnOnce() -> bool) -> Result<bool> {
    for name in PAYLOAD {
        ensure!(
            regular(&dir.join(name)) && regular(&new.join(name)),
            tr!("Missing or linked file.", "Fichier manquant ou lié.")
        );
        fs::copy(dir.join(name), old.join(name))?;
        File::options()
            .write(true)
            .open(old.join(name))?
            .sync_all()?;
    }
    let mut count = 0;
    for name in PAYLOAD {
        if replace(&new.join(name), &dir.join(name)).is_err() {
            break;
        }
        count += 1;
    }
    if count == PAYLOAD.len() && healthy() {
        return Ok(true);
    }
    let mut failed = false;
    for name in PAYLOAD[..count].iter().rev() {
        failed |= replace(&old.join(name), &dir.join(name)).is_err();
    }
    ensure!(
        !failed,
        tr!(
            "Restore incomplete. Backup preserved.",
            "Restauration incomplète. Sauvegarde conservée."
        )
    );
    Ok(false)
}

fn start(dir: &Path, stage: &Path, tag: &str) -> bool {
    let Ok(mut child) = Command::new(dir.join(APP))
        .current_dir(dir)
        .arg(RESUME)
        .arg(stage.file_name().unwrap())
        .arg(tag)
        .spawn()
    else {
        return false;
    };
    if tag == "rollback" {
        return true;
    }
    for _ in 0..450 {
        if child.try_wait().ok().flatten().is_some() {
            return false;
        }
        if let Ok(ack) = fs::read_to_string(stage.join("healthy")) {
            if ack.is_empty() {
                pause();
                continue;
            }
            if ack == tag {
                return true;
            }
            break;
        }
        pause();
    }
    // Only the just-spawned, unresponsive child, never another GitLuneo instance.
    let _ = child.kill();
    let _ = child.wait();
    false
}

fn register_version(dir: &Path, version: &str) {
    use windows_sys::w;
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\GitLuneo");
    let mut buf = [0u16; 32768];
    let mut len = std::mem::size_of_val(&buf) as u32;
    // SAFETY: NUL-terminated constant names, bounded mutable buffer and byte sizes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if status != 0 {
        return;
    }
    let path =
        String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())]);
    // A portable copy must never change the registered installed edition.
    if !matches!((fs::canonicalize(path),fs::canonicalize(dir)),(Ok(a),Ok(b)) if a==b) {
        return;
    }
    let value: Vec<u16> = std::ffi::OsStr::new(version)
        .encode_wide()
        .chain([0])
        .collect();
    // SAFETY: the live UTF-16 vector includes its terminator in the byte length.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            w!("DisplayVersion"),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        );
    }
}

fn worker(stage: &Path, pid: u32) -> Result<()> {
    let dir = stage
        .parent()
        .context(tr!("Invalid location.", "Emplacement invalide."))?;
    let _lock = File::options()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE)
        .open(dir.join(".gitluneo-update.lock"))
        .context(tr!(
            "Another update is in progress or the folder is protected.",
            "Une autre mise à jour est en cours ou le dossier est protégé."
        ))?;
    let new = stage.join("new");
    let old = stage.join("old");
    fs::create_dir(&new)?;
    fs::create_dir(&old)?;
    let tag = authenticate(stage, &new)?;
    ensure!(
        fs::read(dir.join(APP))? == fs::read(stage.join(HELPER))?,
        tr!("The application has changed.", "L’application a changé.")
    );
    // SAFETY: request only permission to wait, and close the handle after waiting.
    let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    ensure!(
        !parent.is_null(),
        tr!("Application already closed.", "Application déjà fermée.")
    );
    let approved = (|| -> Result<bool> {
        fs::write(stage.join("ready"), b"")?;
        for _ in 0..600 {
            if stage.join("cancel").exists() {
                break;
            }
            if stage.join("go").exists() {
                // SAFETY: the parent handle remains live and is only waited on here.
                return Ok(unsafe { WaitForSingleObject(parent, 30000) } == WAIT_OBJECT_0);
            }
            pause()
        }
        Ok(false)
    })();
    // SAFETY: this is the only close of the non-null handle above.
    unsafe {
        CloseHandle(parent);
    }
    if !approved? {
        return Ok(());
    }
    let result = swap(dir, &new, &old, || start(dir, stage, &tag));
    match result {
        Ok(true) => register_version(dir, tag.trim_start_matches('v')),
        Ok(false) => ensure!(
            start(dir, stage, "rollback"),
            tr!(
                "Could not restart the previous version.",
                "Impossible de relancer la version précédente."
            )
        ),
        Err(err) => {
            let _ = start(dir, stage, "rollback");
            return Err(err);
        }
    }
    Ok(())
}

pub fn dispatch() -> bool {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(APPLY)) {
        return false;
    }
    let Ok(path) = env::current_exe() else {
        return true;
    };
    let Some(stage) = path.parent() else {
        return true;
    };
    if path.file_name().is_none_or(|n| n != HELPER)
        || !stage
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(valid_name)
    {
        return true;
    }
    if let Some(pid) = args.next().and_then(|s| s.to_str()?.parse().ok()) {
        match worker(stage, pid) {
            Ok(()) => {
                let _ = fs::write(stage.join("done"), b"");
            }
            Err(err) => {
                let _ = fs::write(stage.join("error"), err.to_string());
            }
        }
    }
    true
}

pub fn first_frame() -> Option<&'static str> {
    let mut args = env::args_os().skip(1);
    if args.next()?.to_str()? != RESUME {
        return None;
    }
    let name = args.next()?.into_string().ok()?;
    let tag = args.next()?.into_string().ok()?;
    if !valid_name(&name) {
        return None;
    }
    let dir = location().ok()?;
    let stage = dir.join(name);
    let restored = tag == "rollback";
    thread::spawn(move || {
        if !fs::symlink_metadata(&stage)
            .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
            || !regular(&stage.join("go"))
        {
            return;
        }
        if !restored {
            let _ = fs::write(stage.join("healthy"), format!("v{CURRENT}"));
        }
        for _ in 0..150 {
            if stage.join("done").exists() {
                if fs::remove_file(stage.join(HELPER)).is_err() {
                    pause();
                    continue;
                }
                // Remove only the updater's known files, never a project folder.
                for child in ["old", "new"] {
                    let sub = stage.join(child);
                    if fs::symlink_metadata(&sub)
                        .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
                    {
                        for f in PAYLOAD {
                            let _ = fs::remove_file(sub.join(f));
                        }
                        let _ = fs::remove_dir(sub);
                    }
                }
                for f in [ZIP, MANIFEST, "go", "ready", "healthy", "done"] {
                    let _ = fs::remove_file(stage.join(f));
                }
                let _ = fs::remove_dir(stage);
                return;
            }
            pause()
        }
    });
    Some(if restored {
        tr!(
            "Update failed. Previous version restored.",
            "Échec de la mise à jour. Version précédente restaurée."
        )
    } else if crate::Language::current() == crate::Language::English {
        concat!("GitLuneo ", env!("CARGO_PKG_VERSION"), " is installed.")
    } else {
        concat!("GitLuneo ", env!("CARGO_PKG_VERSION"), " est installé.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commits_all_files_or_restores_the_originals() -> Result<()> {
        for ready in [true, false] {
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path();
            let old = dir.join("old");
            let new = dir.join("new");
            fs::create_dir(&old)?;
            fs::create_dir(&new)?;
            fs::write(dir.join("kept.txt"), b"mine")?;
            for file in PAYLOAD {
                fs::write(dir.join(file), b"original")?;
                fs::write(new.join(file), b"upgraded")?;
            }
            assert_eq!(swap(dir, &new, &old, || ready)?, ready);
            for file in PAYLOAD {
                assert_eq!(
                    fs::read(dir.join(file))?,
                    if ready { b"upgraded" } else { b"original" }
                );
            }
            assert_eq!(fs::read(dir.join("kept.txt"))?, b"mine");
        }
        Ok(())
    }
    #[test]
    fn extraction_never_uses_an_archive_path() -> Result<()> {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in [APP, "README.txt", "LICENSE.txt", "../unexpected.txt"] {
            writer.start_file(name, zip::write::SimpleFileOptions::default())?;
            writer.write_all(b"test")?;
        }
        let bytes = writer.finish()?.into_inner();
        let tmp = tempfile::tempdir()?;
        let dest = tmp.path().join("stage");
        fs::create_dir(&dest)?;
        assert!(extract(&bytes, &dest).is_err());
        assert!(!tmp.path().join("unexpected.txt").exists());
        assert!(!valid_name(".gitluneo-update-../project"));
        Ok(())
    }
}
