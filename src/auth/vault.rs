//! Windows credentials scoped to this application and this Windows user.
use anyhow::{Context, Result, ensure};
use std::{io, ptr, slice};
use windows_sys::Win32::{Foundation::ERROR_NOT_FOUND, Security::Credentials::*};

const LEGACY_PREFIX: &str = "GitLuneo:github.com:";
const FINE_PREFIX: &str = "GitLuneo:fine:github.com:";
const PREFIX: &str = "GitLuneo:gcm:github.com:";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn target(account: &str) -> Vec<u16> {
    wide(&format!("{PREFIX}{}", account.to_ascii_lowercase()))
}

fn check(ok: i32) -> Result<bool> {
    if ok != 0 {
        return Ok(true);
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
        return Ok(false);
    }
    Err(e).context(tr!(
        "Windows Credential Manager is unavailable.",
        "Le gestionnaire d’identifiants Windows est indisponible."
    ))
}

pub(super) fn write(account: &str, data: &mut [u8]) -> Result<()> {
    ensure!(
        !data.is_empty() && data.len() <= CRED_MAX_CREDENTIAL_BLOB_SIZE as usize,
        tr!(
            "The GitHub session is too large to save.",
            "Session GitHub trop volumineuse."
        )
    );
    let mut name = target(account);
    let mut user = wide(account);
    let item = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlob: data.as_mut_ptr(),
        CredentialBlobSize: data.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: all backing buffers remain live for the synchronous call.
    ensure!(
        check(unsafe { CredWriteW(&item, 0) })?,
        tr!(
            "Could not save the session.",
            "Enregistrement de la session impossible."
        )
    );
    Ok(())
}

pub(super) fn read(account: &str) -> Result<Option<Vec<u8>>> {
    let mut item = ptr::null_mut();
    // SAFETY: the target has a NUL terminator. CredReadW owns the returned
    // allocation until we release it after copying its length-delimited blob.
    unsafe {
        if !check(CredReadW(
            target(account).as_ptr(),
            CRED_TYPE_GENERIC,
            0,
            &mut item,
        ))? {
            return Ok(None);
        }
        let blob = (*item).CredentialBlob;
        let size = (*item).CredentialBlobSize as usize;
        let data = if blob.is_null() || size == 0 {
            Vec::new()
        } else {
            slice::from_raw_parts(blob, size).to_vec()
        };
        CredFree(item.cast());
        Ok(Some(data))
    }
}

pub(super) fn delete(account: &str) -> Result<()> {
    delete_target(&target(account))
}
fn delete_target(name: &[u16]) -> Result<()> {
    // SAFETY: the temporary target is NUL terminated and valid for this call.
    check(unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) })?;
    Ok(())
}

pub(super) fn users() -> Result<Vec<String>> {
    list(PREFIX)
}
pub(super) fn delete_legacy(login: &str) -> Result<()> {
    for prefix in [LEGACY_PREFIX, FINE_PREFIX] {
        delete_target(&wide(&format!("{prefix}{}", login.to_ascii_lowercase())))?;
    }
    Ok(())
}
pub(super) fn retire_legacy() -> Result<()> {
    for prefix in [LEGACY_PREFIX, FINE_PREFIX] {
        for login in list(prefix)? {
            if super::valid_login(&login) {
                delete_legacy(&login)?;
            }
        }
    }
    Ok(())
}
fn list(prefix: &str) -> Result<Vec<String>> {
    let mut count = 0;
    let mut items = ptr::null_mut();
    let mut users = Vec::new();
    // SAFETY: the API returns count entries and NUL-terminated account names
    // in one allocation. Copy only our own usernames before releasing it.
    unsafe {
        if !check(CredEnumerateW(
            wide(&format!("{prefix}*")).as_ptr(),
            0,
            &mut count,
            &mut items,
        ))? {
            return Ok(users);
        }
        for &entry in slice::from_raw_parts(items, count as usize) {
            let name = (*entry).UserName;
            if name.is_null() || (*entry).Type != CRED_TYPE_GENERIC {
                continue;
            }
            let mut n = 0;
            while n < 101 && *name.add(n) != 0 {
                n += 1;
            }
            let user = String::from_utf16_lossy(slice::from_raw_parts(name, n));
            if super::valid_login(&user) {
                users.push(user)
            }
        }
        CredFree(items.cast());
    }
    Ok(users)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "writes and removes an isolated dummy credential for the current Windows user"]
    fn temporary_windows_credential() -> Result<()> {
        let user = format!(
            "GitLuneoTest-{}-{}",
            std::process::id(),
            crate::model::now()
        );
        assert!(read(&user)?.is_none());
        write(&user, &mut [1, 2, 3])?;
        let loaded = read(&user.to_lowercase());
        let names = users();
        delete(&user)?;
        assert_eq!(loaded?, Some(vec![1, 2, 3]));
        assert!(names?.contains(&user));
        assert!(read(&user)?.is_none());
        Ok(())
    }
}
