//! Git Credential Manager owns the browser / device flow. Consume the single
//! verified response directly, without a second account-list or helper lookup.
use super::{Grant, valid_login};
use anyhow::{Context, Result, ensure};
use std::{
    io::Write,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Browser,
    Device,
}

#[derive(Clone)]
pub struct SignIn {
    method: Method,
    cancelled: Arc<AtomicBool>,
}
impl SignIn {
    pub fn new(method: Method) -> Self {
        Self {
            method,
            cancelled: Arc::default(),
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            !self.cancelled.load(Ordering::Acquire),
            tr!("Sign-in cancelled.", "Connexion annulée.")
        );
        Ok(())
    }
    pub(crate) fn start(&self) -> Result<(String, Grant)> {
        self.check()?;
        let mut cmd = crate::git_cmd::manager()?;
        // Never allow a repository, development OAuth override, askpass
        // program or trace destination to control this sign-in.
        let cwd = tempfile::tempdir()?;
        cmd.current_dir(cwd.path()).arg("get");
        configure(&mut cmd, self.method);
        self.run(&mut cmd, Duration::from_secs(300))
    }
    fn run(&self, cmd: &mut Command, limit: Duration) -> Result<(String, Grant)> {
        let mut child = cmd
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context(tr!(
                "Could not start Git Credential Manager. Run Setup again.",
                "Git Credential Manager indisponible. Relance l’installation."
            ))?;
        let start = Instant::now();
        let wait = (|| -> Result<()> {
            let mut input = child.stdin.take().context("GCM stdin")?;
            input.write_all(b"protocol=https\nhost=github.com\n\n")?;
            drop(input);
            loop {
                self.check()?;
                ensure!(
                    start.elapsed() < limit,
                    tr!(
                        "Git sign-in timed out. Try the other sign-in method.",
                        "Délai dépassé. Essaie l’autre méthode de connexion."
                    )
                );
                if let Some(status) = child.try_wait()? {
                    ensure!(
                        status.success(),
                        tr!(
                            "Git sign-in cancelled or unavailable. Try the other method.",
                            "Connexion annulée ou indisponible. Essaie l’autre méthode."
                        )
                    );
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        })();
        if let Err(e) = wait {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let output = child.wait_with_output()?;
        self.check()?;
        parse(&output.stdout)
    }
}

fn configure(cmd: &mut Command, method: Method) {
    for (name, _) in std::env::vars_os() {
        let key = name.to_string_lossy().to_ascii_uppercase();
        if key.starts_with("GCM_") || key.starts_with("GIT_") || key == "SSH_ASKPASS" {
            cmd.env_remove(name);
        }
    }
    // A one-shot OAuth exchange, separate from the user's Git accounts.
    // GitLuneo persists its own session only after GitHub confirms the login.
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "NUL")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_CREDENTIAL_STORE", "none")
        .env("GCM_PROVIDER", "github")
        .env("GCM_INTERACTIVE", "true")
        .env("GCM_GUI_PROMPT", "true")
        .env(
            "GCM_GITHUB_AUTHMODES",
            match method {
                Method::Browser => "browser",
                Method::Device => "device",
            },
        );
}

fn parse(data: &[u8]) -> Result<(String, Grant)> {
    let bad = tr!(
        "Git did not confirm the GitHub account. Try again.",
        "Git n’a pas confirmé le compte GitHub. Réessaie."
    );
    ensure!(data.len() <= 4096, bad);
    let response = std::str::from_utf8(data).map_err(|_| anyhow::anyhow!(bad))?;
    let mut name = None;
    let mut token = None;
    for line in response.lines().filter(|s| !s.is_empty()) {
        let (key, value) = line.split_once('=').context(bad)?;
        match key {
            "username" => ensure!(valid_login(value) && name.replace(value).is_none(), bad),
            "password" => ensure!(token.replace(value).is_none(), bad),
            "protocol" => ensure!(value == "https", bad),
            "host" => ensure!(value.eq_ignore_ascii_case("github.com"), bad),
            _ => {}
        }
    }
    Ok((
        name.context(bad)?.to_owned(),
        Grant::new(token.context(bad)?, false)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gcm_response_requires_one_account_and_never_echoes_credentials() {
        let token = format!("gho_{}", "z".repeat(36));
        let input = format!(
            "protocol=https\r\nhost=github.com\r\nusername=alice\r\npassword={token}\r\n\r\n"
        );
        let (login, grant) = parse(input.as_bytes()).unwrap();
        assert_eq!(login, "alice");
        assert!(!grant.write);
        for bad in [
            input.replace("github.com", "example.org"),
            input.replace("https", "http"),
            input.replace("alice", "a/b"),
            input.replace("username", "other"),
            input.replace("password", "other"),
            input.replace("gho_", "github_pat_"),
            format!("{input}username=bob\n"),
            format!("{input}password=other\n"),
        ] {
            let msg = parse(bad.as_bytes()).err().unwrap().to_string();
            assert!(!msg.contains(&token));
        }
    }
    #[test]
    fn only_explicit_interaction_permits_oauth() {
        for (method, label) in [(Method::Browser, "browser"), (Method::Device, "device")] {
            let mut cmd = Command::new("fixture");
            configure(&mut cmd, method);
            let env: std::collections::BTreeMap<_, _> = cmd
                .get_envs()
                .filter_map(|(k, v)| Some((k.to_str()?, v?.to_str()?)))
                .collect();
            assert_eq!(env["GCM_GITHUB_AUTHMODES"], label);
            assert_eq!(env["GCM_CREDENTIAL_STORE"], "none");
            assert_eq!(env["GCM_PROVIDER"], "github");
            let flow = SignIn::new(method);
            flow.clone().cancel();
            assert!(flow.start().is_err());
        }
    }
    #[test]
    fn helper_uses_one_response_and_can_be_stopped() {
        fn mock(script: &str) -> Command {
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
            cmd
        }
        let flow = SignIn::new(Method::Browser);
        let mut cmd = mock(
            r#"if ([Console]::In.ReadToEnd() -cne "protocol=https`nhost=github.com`n`n") {exit 2}; 'username=demo'; 'password=gho_'+('z'*36)"#,
        );
        let (name, grant) = flow.run(&mut cmd, Duration::from_secs(25)).unwrap();
        assert_eq!(name, "demo");
        assert!(grant.require_write().is_err());
        let mut failed = mock("'username=demo';'password=gho_'+('z'*36);exit 2");
        assert!(flow.run(&mut failed, Duration::from_secs(25)).is_err());
        let mut hung = mock("Start-Sleep -Seconds 30");
        assert!(flow.run(&mut hung, Duration::from_millis(150)).is_err());
    }
}
