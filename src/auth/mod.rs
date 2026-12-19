//! Personal tokens go straight to GitHub. Never read old OAuth grants or
//! fall back to a Git helper with unrelated permissions.
mod vault;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub const TOKENS: &str = "https://github.com/settings/personal-access-tokens";
pub const LEGACY: &str =
    "https://github.com/settings/connections/applications/Ov23lipvs0mW3lllAZhJ";
pub fn read_only() -> &'static str {
    tr!(
        "GitHub is read only. Change access in Settings.",
        "Lecture seule sur GitHub. Modifie ton accès dans Réglages."
    )
}

pub fn create_url(write: bool) -> String {
    let (label, contents) = if write {
        (tr!("Write", "Ecriture"), "write")
    } else {
        (tr!("Read", "Lecture"), "read")
    };
    format!(
        "{TOKENS}/new?name=GitLuneo%20{label}&expires_in=90&contents={contents}&pull_requests=read&actions=read"
    )
}

pub(crate) fn valid_login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

// This is an application-side ceiling, not a claim about a token's actual
// server permissions. GitHub enforces the repository selection and scope.
#[derive(Serialize, Deserialize)]
pub struct Grant {
    pub(crate) token: String,
    #[serde(default)]
    pub(crate) write: bool,
}
impl Grant {
    pub fn new(input: &str, write: bool) -> Result<Self> {
        let token = input.trim();
        ensure!(
            token.starts_with("github_pat_")
                && (32..=255).contains(&token.len())
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            tr!(
                "Paste only a fine-grained GitHub token.",
                "Colle un jeton GitHub à permissions fines, sans autre texte."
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
            "Reconnect this account with a fine-grained token.",
            "Reconnecte ce compte avec un jeton à permissions fines."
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
        vault::retire_oauth()?;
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
    fn templates_only_raise_contents_by_explicit_choice() {
        for write in [false, true] {
            let url = reqwest::Url::parse(&create_url(write)).unwrap();
            assert_eq!(url.origin().ascii_serialization(), "https://github.com");
            assert_eq!(url.path(), "/settings/personal-access-tokens/new");
            let params: std::collections::BTreeMap<_, _> = url.query_pairs().collect();
            assert_eq!(params.len(), 5);
            assert_eq!(params["expires_in"], "90");
            assert_eq!(params["contents"], if write { "write" } else { "read" });
            assert_eq!(params["actions"], "read");
            assert_eq!(params["pull_requests"], "read");
        }
    }
    #[test]
    fn reject_other_tokens_and_legacy_storage() {
        for t in [
            "",
            "github_pat_short",
            "ghp_classic",
            "gho_legacy",
            "github_pat_this_is_not_a_valid_token\nextra",
        ] {
            assert!(Grant::new(t, false).is_err());
        }
        let secret = format!("github_pat_{}", "x".repeat(55));
        let g = Grant::new(&secret, false).unwrap();
        assert!(g.require_write().is_err());
        assert!(Grant::new(&secret, true).unwrap().require_write().is_ok());
        let missing: Grant = serde_json::from_value(serde_json::json!({"token":secret})).unwrap();
        assert!(!missing.write);
    }
}
