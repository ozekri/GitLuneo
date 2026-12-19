//! Only explicit GCM sign-ins may create sessions. Never import credentials from
//! a repository, another Git helper or a previous version of GitLuneo.
mod gcm;
pub use gcm::{Method, SignIn};
pub const REVOKE: &str = "https://github.com/settings/applications";
mod vault;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub fn read_only() -> &'static str {
    tr!(
        "GitLuneo is read only. Change access in Settings.",
        "Lecture seule dans GitLuneo. Modifie ton accès dans Réglages."
    )
}

pub(crate) fn valid_login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

// Read-only is a local limit on GitLuneo operations. It cannot narrow
// the OAuth permissions GitHub grants to Git Credential Manager.
#[derive(Serialize, Deserialize)]
pub struct Grant {
    pub(crate) token: String,
    #[serde(default)]
    pub(crate) write: bool,
}
impl Grant {
    pub(crate) fn new(token: &str, write: bool) -> Result<Self> {
        ensure!(
            token.starts_with("gho_")
                && (32..=255).contains(&token.len())
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            tr!(
                "Git did not return a GitHub OAuth session. Try signing in again.",
                "Session GitHub non reconnue. Relance la connexion avec Git."
            )
        );
        Ok(Self {
            token: token.to_owned(),
            write,
        })
    }
    pub(crate) fn require_write(&self) -> Result<()> {
        ensure!(self.write, read_only());
        Ok(())
    }
}

pub(crate) fn save(login: &str, grant: &Grant) -> Result<()> {
    ensure!(
        valid_login(login),
        tr!(
            "GitHub account not recognized.",
            "Compte GitHub non reconnu."
        )
    );
    vault::delete_legacy(login)?;
    vault::write(login, &mut serde_json::to_vec(grant)?)
}
pub(crate) fn users() -> Result<Vec<String>> {
    vault::users()
}
pub(crate) fn load(login: &str) -> Result<Grant> {
    ensure!(
        valid_login(login),
        tr!("Choose a GitHub account.", "Choisis un compte GitHub.")
    );
    let Some(bytes) = vault::read(login)? else {
        anyhow::bail!(tr!(
            "Reconnect this account with Git.",
            "Reconnecte ce compte avec Git."
        ));
    };
    let grant: Grant = serde_json::from_slice(&bytes).map_err(|_| {
        anyhow::anyhow!(tr!(
            "Invalid session. Reconnect this account.",
            "Session invalide. Reconnecte ce compte."
        ))
    })?;
    Grant::new(&grant.token, grant.write)
}

pub(crate) fn forget(login: &str, all: bool) -> Result<()> {
    if all {
        for user in users()? {
            vault::delete(&user)?;
        }
        vault::retire_legacy()?;
    } else if valid_login(login) {
        vault::delete(login)?;
        vault::delete_legacy(login)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_gcm_oauth_sessions_are_accepted_and_default_to_read_only() {
        for token in [
            "",
            "gho_short",
            "ghp_classic",
            &format!("github_pat_{}", "a".repeat(55)),
            &format!("gho_{}\\n", "x".repeat(40)),
        ] {
            assert!(Grant::new(token, true).is_err());
        }
        let secret = format!("gho_{}", "x".repeat(36));
        let grant = Grant::new(&secret, false).unwrap();
        assert!(grant.require_write().is_err());
        assert!(Grant::new(&secret, true).unwrap().require_write().is_ok());
        let missing: Grant = serde_json::from_value(serde_json::json!({"token":secret})).unwrap();
        assert!(missing.require_write().is_err());
    }
}
