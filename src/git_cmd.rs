//! Git may have been installed after the process that launched GitLuneo.
use anyhow::{Context, Result};
use std::{env, path::PathBuf, process::Command};

fn install(root: windows_sys::Win32::System::Registry::HKEY) -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::{Win32::System::Registry::*, w};
    let mut buffer = [0u16; 32768];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: NUL-terminated constant names, bounded output in bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            w!("Software\\GitForWindows"),
            w!("InstallPath"),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let end = buffer.iter().position(|c| *c == 0)?;
    Some(PathBuf::from(OsString::from_wide(&buffer[..end])))
}

fn locate(dirs: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    dirs.filter(|p| p.is_absolute())
        .map(|p| p.join("git.exe"))
        .find(|p| p.is_file())
}

pub(crate) fn command() -> Result<Command> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let path = env::var_os("PATH").unwrap_or_default();
    let roots = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .filter_map(install)
        .chain(env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs/Git")))
        .chain(env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Git")));
    let dirs = env::split_paths(&path).chain(roots.map(|p| p.join("cmd")));
    let exe = locate(dirs).context(tr!(
        "This operation requires Git. Run GitLuneo Setup again to install it.",
        "Cette opération nécessite Git. Relance l’installeur de GitLuneo pour l’ajouter."
    ))?;
    Ok(Command::new(exe))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_relative_and_missing_folders_and_finds_fresh_install() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(locate([PathBuf::from("."), dir.path().to_owned()].into_iter()).is_none());
        let installed = dir.path().join("Git test").join("cmd");
        std::fs::create_dir_all(&installed)?;
        let file = installed.join("git.exe");
        std::fs::write(&file, b"mock")?;
        assert_eq!(
            locate([dir.path().to_owned(), installed].into_iter()),
            Some(file)
        );
        Ok(())
    }
}
