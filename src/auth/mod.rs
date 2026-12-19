//! Public OAuth client. No local callback, Git installation or client secret.
mod vault;
use crate::model::now;
use anyhow::{Context, Result, bail, ensure};
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const CLIENT_ID: &str = "Ov23lipvs0mW3lllAZhJ";
pub const DEVICE_URL: &str = "https://github.com/login/device";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
const TIMEOUT: &str = "Le code a expiré. Lance une nouvelle connexion.";
const RECONNECT: &str = "Session GitHub expirée. Reconnecte ce compte.";
// Refresh tokens rotate on use. Serialize credential changes across the
// sync, history and action workers. Never acquire this lock on the UI thread.
static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn valid_login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

#[derive(Deserialize)]
struct Challenge {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: u64,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Answer {
    error: String,
    interval: u64,
    access_token: String,
    refresh_token: String,
    expires_in: Option<u64>,
    token_type: String,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Grant {
    pub token: String,
    refresh: String,
    pub expires: i64,
}
impl Answer {
    fn grant(self) -> Result<Grant> {
        ensure!(
            self.error.is_empty()
                && self.token_type.eq_ignore_ascii_case("bearer")
                && !self.access_token.is_empty(),
            "Réponse d’autorisation GitHub invalide."
        );
        let expires = match self.expires_in {
            Some(seconds) => now().saturating_add(i64::try_from(seconds).unwrap_or(i64::MAX)),
            None => i64::MAX,
        };
        Ok(Grant {
            token: self.access_token,
            refresh: self.refresh_token,
            expires,
        })
    }
    fn delay(&self, interval: u64) -> Result<Option<u64>> {
        Ok(match self.error.as_str() {
            "authorization_pending" => Some(interval),
            "slow_down" => Some(interval.saturating_add(5).max(self.interval)),
            "access_denied" => bail!("Connexion refusée sur GitHub."),
            "expired_token" | "incorrect_device_code" => bail!(TIMEOUT),
            "" => None,
            _ => bail!("GitHub n’a pas accepté cette demande de connexion."),
        })
    }
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("GitLuneo/", env!("CARGO_PKG_VERSION")))
        .redirect(Policy::none())
        .https_only(true)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()?)
}
fn post<T: serde::de::DeserializeOwned>(
    client: &Client,
    url: &str,
    fields: &[(&str, &str)],
) -> Result<T> {
    let response = client
        .post(url)
        .header("Accept", "application/json")
        .form(fields)
        .send()
        .context("Connexion à GitHub impossible. Vérifie ton réseau.")?;
    ensure!(
        response.status().is_success(),
        "GitHub est indisponible ou sa limite est atteinte. Réessaie plus tard."
    );
    response
        .json()
        .context("Réponse de connexion GitHub invalide.")
}

fn challenge(client: &Client) -> Result<Challenge> {
    let c: Challenge = post(
        client,
        "https://github.com/login/device/code",
        &[("client_id", CLIENT_ID), ("scope", "repo")],
    )?;
    ensure!(
        c.verification_uri == DEVICE_URL
            && !c.device_code.is_empty()
            && (1..=1800).contains(&c.expires_in)
            && (1..=120).contains(&c.interval)
            && (4..=20).contains(&c.user_code.len())
            && c.user_code
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "Code de connexion GitHub invalide."
    );
    Ok(c)
}
fn poll(client: &Client, c: &Challenge) -> Result<Answer> {
    post(
        client,
        TOKEN_URL,
        &[
            ("client_id", CLIENT_ID),
            ("device_code", &c.device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ],
    )
}

fn save(login: &str, grant: &Grant) -> Result<()> {
    ensure!(valid_login(login), "Nom de compte GitHub invalide.");
    vault::write(login, &mut serde_json::to_vec(grant)?)
}
pub(crate) fn users() -> Result<Vec<String>> {
    vault::users()
}

pub(crate) fn load(login: &str) -> Result<Option<Grant>> {
    ensure!(valid_login(login), "Compte GitHub non reconnu.");
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(bytes) = vault::read(login)? else {
        return Ok(None);
    };
    let grant: Grant = serde_json::from_slice(&bytes).context(RECONNECT)?;
    if grant.expires > now() + 120 {
        return Ok(Some(grant));
    }
    ensure!(!grant.refresh.is_empty(), RECONNECT);
    let response: Answer = post(
        &client()?,
        TOKEN_URL,
        &[
            ("client_id", CLIENT_ID),
            ("refresh_token", &grant.refresh),
            ("grant_type", "refresh_token"),
        ],
    )?;
    ensure!(response.error.is_empty(), RECONNECT);
    let next = response.grant()?;
    // The old refresh token is now invalid. Persist the replacement immediately.
    save(login, &next)?;
    Ok(Some(next))
}

pub(crate) fn forget(login: &str, all: bool) -> Result<()> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if all {
        for user in users()? {
            vault::delete(&user)?;
        }
    } else if valid_login(login) {
        vault::delete(login)?;
    }
    Ok(())
}

pub enum Status {
    Code(String),
    Done(Result<String, String>),
}
pub struct Login {
    events: mpsc::Receiver<Status>,
    // Dropping this sender wakes a sleeping poller and cancels that attempt.
    _cancel: mpsc::Sender<()>,
}
impl Login {
    pub fn start(ctx: egui::Context) -> Self {
        let (send, events) = mpsc::channel();
        let (_cancel, cancel) = mpsc::channel();
        thread::spawn(move || {
            let result = authorize(&cancel, |code| {
                send.send(Status::Code(code))
                    .is_ok()
                    .then(|| ctx.request_repaint())
                    .is_some()
            });
            if send
                .send(Status::Done(result.map_err(|e| e.to_string())))
                .is_ok()
            {
                ctx.request_repaint()
            }
        });
        Self { events, _cancel }
    }
    pub fn next_event(&self) -> Option<Status> {
        match self.events.try_recv() {
            Ok(s) => Some(s),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Status::Done(Err("Connexion interrompue.".into())))
            }
        }
    }
}

fn authorize(cancel: &mpsc::Receiver<()>, show: impl FnOnce(String) -> bool) -> Result<String> {
    let client = client()?;
    let mut c = challenge(&client)?;
    let deadline = Instant::now() + Duration::from_secs(c.expires_in);
    ensure!(show(std::mem::take(&mut c.user_code)), "Connexion annulée.");
    let mut wait = c.interval;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(
            cancel.recv_timeout(Duration::from_secs(wait).min(remaining))
                == Err(mpsc::RecvTimeoutError::Timeout),
            "Connexion annulée."
        );
        ensure!(Instant::now() < deadline, TIMEOUT);
        let answer = poll(&client, &c)?;
        if let Some(next) = answer.delay(wait)? {
            wait = next;
            continue;
        }
        let grant = answer.grant()?;
        let login = crate::github::Api::from_token(&grant.token, grant.expires)?.1;
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ensure!(
            cancel.try_recv() == Err(mpsc::TryRecvError::Empty),
            "Connexion annulée."
        );
        save(&login, &grant)?;
        return Ok(login);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn answer(error: &str) -> Answer {
        Answer {
            error: error.into(),
            ..Default::default()
        }
    }
    #[test]
    fn honors_poll_delays_denial_and_expiry() {
        assert_eq!(answer("authorization_pending").delay(5).unwrap(), Some(5));
        assert_eq!(answer("slow_down").delay(5).unwrap(), Some(10));
        let mut slower = answer("slow_down");
        slower.interval = 14;
        assert_eq!(slower.delay(5).unwrap(), Some(14));
        assert!(answer("expired_token").delay(5).is_err());
        assert!(answer("access_denied").delay(5).is_err());
        assert!(answer("unknown").delay(5).is_err());
        assert!(answer("").grant().is_err());
    }
    #[test]
    fn expiring_and_legacy_grants() {
        for expires in [None, Some(28800)] {
            let t = Answer {
                access_token: "fixture".into(),
                refresh_token: "replacement".into(),
                token_type: "bearer".into(),
                expires_in: expires,
                ..Default::default()
            }
            .grant()
            .unwrap();
            assert_eq!(t.expires == i64::MAX, expires.is_none());
            assert_eq!(t.refresh, "replacement");
            assert!(t.expires > now() + 120);
        }
    }
    #[test]
    #[ignore = "starts one anonymous GitHub device flow without printing or submitting any code"]
    fn public_app_accepts_device_flow() -> Result<()> {
        let client = client()?;
        let c = challenge(&client)?;
        thread::sleep(Duration::from_secs(c.interval));
        let answer = poll(&client, &c)?;
        assert!(answer.error == "authorization_pending");
        Ok(())
    }
}
