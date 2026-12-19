//! Public releases only. This client never receives Git credentials or API tokens.
mod install;
#[cfg(test)]
mod tests;
mod ui;
pub use install::{dispatch, first_frame};
pub use ui::Updater;

use anyhow::{Context, Result, bail, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use reqwest::{StatusCode, Url, blocking::Client, redirect};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    time::{Duration, Instant},
};

const LATEST: &str = "https://api.github.com/repos/ozekri/GitLuneo/releases/latest";
const DOWNLOADS: &str = "https://github.com/ozekri/GitLuneo/releases/download";
const ZIP: &str = "GitLuneo-Portable-x64.zip";
const MANIFEST: &str = "GitLuneo-update.json";
const MAX_ZIP: usize = 32 * 1024 * 1024;
const MAX_MANIFEST: usize = 2048;
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const PUBLIC_KEY: &str = include_str!("public-key.hex");

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: usize,
}

#[derive(Clone, Debug)]
struct Offer {
    tag: String,
    size: usize,
    hash: [u8; 32],
    // The helper independently authenticates this exact document before extraction.
    document: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    tag: String,
    size: usize,
    sha256: String,
    signature: String,
}

fn hex<const N: usize>(s: &str) -> Result<[u8; N]> {
    ensure!(
        s.len() == 2 * N && s.is_ascii(),
        tr!("Unknown signature format.", "Format de signature inconnu.")
    );
    let mut bytes = [0; N];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)?;
    }
    Ok(bytes)
}

fn newer(tag: &str, current: &str) -> Result<bool> {
    let v = Version::parse(
        tag.strip_prefix('v')
            .context(tr!("Invalid version.", "Version invalide."))?,
    )?;
    ensure!(
        v.pre.is_empty() && v.build.is_empty(),
        tr!(
            "This version is not a stable release.",
            "Version non stable."
        )
    );
    Ok(v > Version::parse(current)?)
}

impl Release {
    fn asset_size(&self, name: &str, max: usize) -> Result<usize> {
        let mut matching = self.assets.iter().filter(|a| a.name == name);
        let asset = matching.next().context(tr!(
            "Update is incomplete or unsigned.",
            "Mise à jour incomplète ou non signée."
        ))?;
        ensure!(
            matching.next().is_none()
                && asset.state == "uploaded"
                && (1..=max).contains(&asset.size),
            tr!("Invalid update file.", "Fichier de mise à jour invalide.")
        );
        Ok(asset.size)
    }

    fn discover(
        &self,
        current: &str,
        public: &str,
        get: impl FnOnce(&str, usize) -> Result<Vec<u8>>,
    ) -> Result<Option<Offer>> {
        if self.draft || self.prerelease || !newer(&self.tag_name, current)? {
            return Ok(None);
        }
        let size = self.asset_size(ZIP, MAX_ZIP)?;
        let len = self.asset_size(MANIFEST, MAX_MANIFEST)?;
        let bytes = get(&self.tag_name, len)?;
        ensure!(
            bytes.len() == len,
            tr!("Incomplete signature.", "Signature incomplète.")
        );
        let offer = Offer::verify(bytes, current, public)?;
        ensure!(
            self.tag_name == offer.tag && size == offer.size,
            tr!(
                "Version or size mismatch.",
                "Version ou taille incohérente."
            )
        );
        Ok(Some(offer))
    }
}

impl Offer {
    fn verify(document: Vec<u8>, current: &str, public: &str) -> Result<Self> {
        ensure!(
            document.len() <= MAX_MANIFEST,
            tr!("Signature is too large.", "Signature trop volumineuse.")
        );
        let m: Manifest = serde_json::from_slice(&document)
            .context(tr!("Unreadable signature.", "Signature illisible."))?;
        ensure!(
            newer(&m.tag, current)? && (1..=MAX_ZIP).contains(&m.size),
            tr!("Version rejected.", "Version refusée.")
        );
        let hash = hex(&m.sha256)?;
        let key = VerifyingKey::from_bytes(&hex(public.trim())?).map_err(|_| {
            anyhow::anyhow!(tr!(
                "Invalid verification key.",
                "Clé de vérification invalide."
            ))
        })?;
        let msg = format!(
            "GitLuneo/windows-x64/1\n{}\n{}\n{}\n",
            m.tag, m.size, m.sha256
        );
        key.verify_strict(msg.as_bytes(), &Signature::from_bytes(&hex(&m.signature)?))
            .map_err(|_| {
                anyhow::anyhow!(tr!(
                    "Invalid signature. Update blocked.",
                    "Signature invalide. Mise à jour bloquée."
                ))
            })?;
        Ok(Self {
            tag: m.tag,
            size: m.size,
            hash,
            document,
        })
    }

    fn validate(&self, archive: &[u8]) -> Result<()> {
        ensure!(
            archive.len() == self.size && Sha256::digest(archive)[..] == self.hash,
            tr!(
                "Download incomplete or modified. Installation canceled.",
                "Téléchargement incomplet ou modifié. Installation annulée."
            )
        );
        Ok(())
    }
}

fn trusted(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
}

fn client(timeout: u64) -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("GitLuneo-Updates/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_gzip()
        .redirect(redirect::Policy::custom(|hop| {
            if hop.previous().len() < 5 && trusted(hop.url()) {
                hop.follow()
            } else {
                hop.stop()
            }
        }))
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(timeout))
        .build()?)
}

fn response(client: &Client, url: &str) -> Result<reqwest::blocking::Response> {
    let r = client.get(url).send().context(tr!(
        "Could not connect to GitHub.",
        "Connexion à GitHub impossible."
    ))?;
    match r.status() {
        StatusCode::OK => Ok(r),
        StatusCode::NOT_FOUND => bail!(tr!(
            "No public release available.",
            "Aucune version publique disponible."
        )),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            bail!(tr!(
                "GitHub rate limit reached. Try again later.",
                "Limite GitHub atteinte. Réessaie plus tard."
            ))
        }
        _ => bail!(tr!(
            "GitHub is unavailable. Try again later.",
            "GitHub est indisponible. Réessaie plus tard."
        )),
    }
}

fn check() -> Result<Option<Offer>> {
    let client = client(15)?;
    let mut body = Vec::new();
    response(&client, LATEST)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut body)?;
    ensure!(
        body.len() <= 1024 * 1024,
        tr!("GitHub response too large.", "Réponse GitHub trop longue.")
    );
    let release: Release = serde_json::from_slice(&body).context(tr!(
        "Invalid response from GitHub.",
        "Réponse GitHub illisible."
    ))?;
    release.discover(CURRENT, PUBLIC_KEY, |tag, size| {
        let mut data = Vec::new();
        response(&client, &format!("{DOWNLOADS}/{tag}/{MANIFEST}"))?
            .take(size as u64 + 1)
            .read_to_end(&mut data)?;
        Ok(data)
    })
}

fn receive(
    mut src: impl Read,
    offer: &Offer,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Vec<u8>> {
    let mut data = Vec::with_capacity(offer.size);
    let mut buf = [0; 32768];
    let mut stamp = Instant::now();
    loop {
        let n = src
            .read(&mut buf)
            .context(tr!("Download interrupted.", "Téléchargement interrompu."))?;
        if n == 0 {
            break;
        }
        ensure!(
            data.len() + n <= offer.size,
            tr!("Unexpected size.", "Taille inattendue.")
        );
        data.extend_from_slice(&buf[..n]);
        if stamp.elapsed() >= Duration::from_millis(65) || data.len() == offer.size {
            ensure!(
                progress(data.len()),
                tr!("Download canceled.", "Téléchargement annulé.")
            );
            stamp = Instant::now();
        }
    }
    offer.validate(&data)?;
    Ok(data)
}

fn download(offer: &Offer, progress: impl FnMut(usize) -> bool) -> Result<Vec<u8>> {
    let url = format!("{DOWNLOADS}/{}/{ZIP}", offer.tag);
    let response = response(&client(150)?, &url)?;
    ensure!(
        response
            .content_length()
            .is_none_or(|n| n == offer.size as u64),
        tr!("Unexpected size.", "Taille inattendue.")
    );
    receive(response, offer, progress)
}
