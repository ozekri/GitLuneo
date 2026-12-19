use crate::model::*;
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    blocking::{Client, Response},
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
    redirect::Policy,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
    time::Duration,
};

fn git() -> Result<Command> {
    let mut cmd = crate::git_cmd::command()?;
    cmd.current_dir(std::env::temp_dir())
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    Ok(cmd)
}

fn credential(account: &str) -> Result<String> {
    ensure!(!account.is_empty(), "Choisis un compte GitHub.");
    ensure!(
        account
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
        "Identifiant GitHub invalide"
    );
    let mut child = git()?
        .env("GCM_INTERACTIVE", "never")
        .args(["credential", "fill"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Git pour Windows introuvable")?;
    let mut stdin = child.stdin.take().context("Git indisponible")?;
    writeln!(stdin, "protocol=https\nhost=github.com")?;
    writeln!(stdin, "username={account}")?;
    writeln!(stdin)?;
    drop(stdin);
    let output = child.wait_with_output()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|s| s.strip_prefix("password="))
        .filter(|s| !s.is_empty())
        .map(String::from)
        .context("Ce compte Git n’est plus disponible. Reconnecte-le avec GitHub.")
}

fn names(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    for account in text.lines().map(str::trim) {
        if !account.is_empty()
            && account.len() <= 100
            && account
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            && !result
                .iter()
                .any(|a: &String| a.eq_ignore_ascii_case(account))
        {
            result.push(account.to_owned());
        }
    }
    result
}

/// Keep previously saved Git accounts available. Missing Git or GCM never
/// prevents a new device login, including in the portable edition.
pub fn accounts() -> Result<Vec<String>> {
    let mut result = crate::auth::users()?;
    if let Ok(output) = git().and_then(|mut cmd| {
        Ok(cmd
            .args([
                "credential-manager",
                "github",
                "list",
                "--url",
                "https://github.com",
                "--no-ui",
            ])
            .stdin(Stdio::null())
            .output()?)
    }) && output.status.success()
    {
        for name in names(&String::from_utf8_lossy(&output.stdout)) {
            if !result.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                result.push(name)
            }
        }
    }
    Ok(result)
}

#[derive(Clone)]
pub struct Api {
    client: Client,
    expires: i64,
}

const INDEX: &str = r#"
query($after:String){
 viewer {login repositories(first:100,after:$after,orderBy:{field:NAME,direction:ASC},affiliations:[OWNER,COLLABORATOR,ORGANIZATION_MEMBER]){
 pageInfo {hasNextPage endCursor}
 nodes {nameWithOwner isPrivate isArchived isFork pushedAt defaultBranchRef{name}
 primaryLanguage{name color}
 pullRequests(states:OPEN){totalCount}
 refs(refPrefix:"refs/heads/",first:25){pageInfo{hasNextPage endCursor} nodes{name target{oid}}}
 }
 }}
}"#;
const HEADS: &str = r#"
query($owner:String!,$name:String!,$after:String!){
 repository(owner:$owner,name:$name){
 refs(refPrefix:"refs/heads/",first:100,after:$after){pageInfo{hasNextPage endCursor} nodes{name target{oid}}}
 }
}"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page<T> {
    page_info: Info,
    nodes: Vec<T>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    has_next_page: bool,
    end_cursor: Option<String>,
}
impl Info {
    fn next(self) -> Result<Option<String>> {
        if self.has_next_page {
            Ok(Some(self.end_cursor.context("Page GitHub incomplète")?))
        } else {
            Ok(None)
        }
    }
}
#[derive(Deserialize)]
struct Ref {
    name: String,
    target: Target,
}
#[derive(Deserialize)]
struct Target {
    oid: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    name_with_owner: String,
    is_private: bool,
    is_archived: bool,
    is_fork: bool,
    pushed_at: Option<String>,
    default_branch_ref: Option<Named>,
    primary_language: Option<Named>,
    pull_requests: Count,
    refs: Option<Page<Ref>>,
}
#[derive(Deserialize, Default)]
struct Named {
    name: String,
    color: Option<String>,
}
#[derive(Deserialize)]
struct Count {
    #[serde(rename = "totalCount")]
    total: u32,
}
fn timestamp(s: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(s).map_or(0, |t| t.timestamp())
}

fn decode(response: Response) -> Result<Value> {
    let status = response.status();
    match status.as_u16() {
        401 => bail!("Connexion GitHub expirée. Reconnectez-vous dans les réglages."),
        403 | 429 => bail!("Accès GitHub limité (droits ou quota). Réessayez plus tard."),
        404 => bail!("Ressource GitHub inaccessible"),
        _ => ensure!(status.is_success(), "GitHub a répondu {status}"),
    }
    response.json().context("Réponse GitHub illisible")
}

impl Api {
    pub fn new(account: &str) -> Result<Self> {
        let (token, expires) = match crate::auth::load(account)? {
            Some(grant) => (grant.token, grant.expires),
            None => (credential(account)?, i64::MAX),
        };
        let (api, login) = Self::from_token(&token, expires)?;
        ensure!(
            login.eq_ignore_ascii_case(account),
            "Le compte GitHub reçu ne correspond pas au compte choisi."
        );
        Ok(api)
    }
    pub(crate) fn fresh(&self) -> bool {
        self.expires > now() + 120
    }
    pub(crate) fn from_token(token: &str, expires: i64) -> Result<(Self, String)> {
        let mut headers = HeaderMap::new();
        let mut value = HeaderValue::from_str(&format!("Bearer {token}"))?;
        value.set_sensitive(true);
        headers.insert(AUTHORIZATION, value);
        let client = Client::builder()
            .user_agent(concat!("GitLuneo/", env!("CARGO_PKG_VERSION")))
            .default_headers(headers)
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(24))
            .build()?;
        let api = Self { client, expires };
        let data = api.query("query { viewer { login } }", json!({}))?;
        let login = data["viewer"]["login"]
            .as_str()
            .filter(|s| crate::auth::valid_login(s))
            .context("GitHub n’a pas confirmé le compte.")?;
        Ok((api, login.to_owned()))
    }

    fn query(&self, q: &str, variables: Value) -> Result<Value> {
        let mut v = decode(
            self.client
                .post("https://api.github.com/graphql")
                .json(&json!({"query":q,"variables":variables}))
                .send()
                .context("GitHub hors ligne ou délai dépassé")?,
        )?;
        if let Some(err) = v["errors"].get(0) {
            bail!(
                "GitHub : {}",
                err["message"].as_str().unwrap_or("requête incomplète")
            );
        }
        Ok(v["data"].take())
    }

    pub fn index(&self) -> Result<(String, Vec<Remote>)> {
        let mut after = None::<String>;
        let mut repos = Vec::new();
        let mut login = String::new();
        loop {
            let mut payload = self.query(INDEX, json!({"after":after}))?;
            let who = payload["viewer"]["login"]
                .as_str()
                .context("Identité GitHub manquante")?;
            ensure!(
                login.is_empty() || login == who,
                "Compte modifié pendant la synchronisation"
            );
            login = who.to_owned();
            let page: Page<Item> =
                serde_json::from_value(payload["viewer"]["repositories"].take())?;
            for item in page.nodes {
                repos.push(self.read_item(item)?);
            }
            after = page.page_info.next()?;
            if after.is_none() {
                break;
            }
        }
        repos.sort_by(|a, b| a.full.cmp(&b.full));
        repos.dedup_by(|a, b| a.full == b.full);
        Ok((login, repos))
    }

    pub fn focused(&self, full: &str) -> Result<Remote> {
        let (owner, name) = full.split_once('/').context("Nom de dépôt invalide")?;
        let q = r#"query($owner:String!,$name:String!){
            repository(owner:$owner,name:$name){
                nameWithOwner isPrivate isArchived isFork pushedAt defaultBranchRef{name}
                primaryLanguage{name color}
                pullRequests(states:OPEN){totalCount}
                refs(refPrefix:"refs/heads/",first:100){pageInfo{hasNextPage endCursor} nodes{name target{oid}}}
            }
        }"#;
        let mut data = self.query(q, json!({"owner":owner,"name":name}))?;
        self.read_item(serde_json::from_value(data["repository"].take())?)
    }

    fn read_item(&self, item: Item) -> Result<Remote> {
        let lang = item.primary_language.unwrap_or_default();
        let mut repo = Remote {
            full: item.name_with_owner,
            private: item.is_private,
            archived: item.is_archived,
            fork: item.is_fork,
            default_branch: item.default_branch_ref.unwrap_or_default().name,
            language: lang.name,
            color: lang.color.unwrap_or_default(),
            pushed: timestamp(item.pushed_at.as_deref().unwrap_or_default()),
            prs: item.pull_requests.total,
            ..Remote::default()
        };
        let (owner, name) = repo.full.split_once('/').context("Nom de dépôt invalide")?;
        let mut refs = item.refs;
        while let Some(p) = refs {
            repo.heads
                .extend(p.nodes.into_iter().map(|r| (r.name, r.target.oid)));
            let Some(cursor) = p.page_info.next()? else {
                break;
            };
            let mut data = self.query(HEADS, json!({"owner":owner,"name":name,"after":cursor}))?;
            refs = Some(serde_json::from_value(data["repository"]["refs"].take())?);
        }
        Ok(repo)
    }

    fn get(&self, repo: &str, path: &str) -> Result<Value> {
        ensure!(
            repo.split('/').count() == 2
                && repo
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/_-.".contains(&c)),
            "Dépôt invalide"
        );
        decode(
            self.client
                .get(format!("https://api.github.com/repos/{repo}/{path}"))
                .send()
                .context("GitHub indisponible")?,
        )
    }
    pub fn merge_remote(
        &self,
        repo: &str,
        source: &crate::ops::Head,
        base: &crate::ops::Head,
    ) -> Result<String> {
        crate::ops::valid_repo(repo)?;
        let current = self.focused(repo)?;
        Self::publish_merge(repo, &current, source, base, |url, body| {
            let response = self
                .client
                .post(url)
                .header("Accept", "application/vnd.github+json")
                .json(&body)
                .send()
                .context("Réponse de GitHub indisponible. Actualisez avant de recommencer.")?;
            Ok(response.status().as_u16())
        })
    }

    fn publish_merge(
        repo: &str,
        current: &Remote,
        source: &crate::ops::Head,
        base: &crate::ops::Head,
        send: impl FnOnce(String, Value) -> Result<u16>,
    ) -> Result<String> {
        ensure!(
            source.name != base.name
                && current.full.eq_ignore_ascii_case(repo)
                && current.heads.get(&source.name) == Some(&source.oid)
                && current.heads.get(&base.name) == Some(&base.oid),
            "Les branches GitHub ont changé. Actualisez avant de fusionner."
        );
        let body = json!({"base":base.name,"head":source.oid,"commit_message":format!("Merge '{}' into '{}'",source.name,base.name)});
        match send(format!("https://api.github.com/repos/{repo}/merges"), body)? {
            201 => Ok(format!(
                "« {} » intégrée dans « {} » sur GitHub",
                source.name, base.name
            )),
            204 => Ok("Les changements sont déjà intégrés sur GitHub.".into()),
            409 => bail!("Conflit détecté par GitHub. Aucun merge effectué."),
            404 => bail!("La branche ou le dépôt n’est plus disponible."),
            403 | 422 => bail!("Fusion bloquée par les droits ou les règles de protection GitHub."),
            code => bail!("GitHub a répondu {code}. Actualisez et contrôlez les branches."),
        }
    }

    /// Resolve explicit GitHub tips in a single request. Cursors are independent:
    /// busy branches may have another page even if their siblings are complete.
    pub fn histories(
        &self,
        repo: &str,
        ids: &[String],
        cursors: &std::collections::HashMap<String, String>,
        limit: usize,
    ) -> Result<Vec<crate::history::RemotePage>> {
        crate::ops::valid_repo(repo)?;
        ensure!(
            (1..=8).contains(&ids.len()) && (1..=100).contains(&limit),
            "Lot d’historiques invalide"
        );
        let (owner, name) = repo.split_once('/').context("Nom incomplet")?;
        let mut vars = json!({"owner":owner,"name":name});
        let mut decl = "query($owner:String!,$name:String!".to_string();
        let mut fields = String::new();
        for (i, id) in ids.iter().enumerate() {
            ensure!(
                id.len() == 40 && id.bytes().all(|c| c.is_ascii_hexdigit()),
                "Version GitHub invalide"
            );
            decl.push_str(&format!(",$id{i}:GitObjectID!,$cur{i}:String"));
            vars[format!("id{i}")] = json!(id);
            vars[format!("cur{i}")] = json!(cursors.get(id));
            fields.push_str(&format!(
                "h{i}:object(oid:$id{i}){{ ... on Commit{{history(first:{limit},after:$cur{i}){{"
            ));
            fields.push_str("pageInfo{hasNextPage endCursor} nodes{oid messageHeadline committedDate author{name} parents(first:12){nodes{oid}}}}}} ");
        }
        decl.push_str("){repository(owner:$owner,name:$name){");
        decl.push_str(&fields);
        decl.push_str("}}");
        let data = self.query(&decl, vars)?;
        let mut pages = Vec::with_capacity(ids.len());
        for (i, sha) in ids.iter().enumerate() {
            let history = &data["repository"][format!("h{i}")]["history"];
            let Some(list) = history["nodes"].as_array() else {
                continue;
            };
            let mut commits = Vec::with_capacity(list.len());
            for node in list {
                let id = node["oid"]
                    .as_str()
                    .context("Commit GitHub non identifié")?;
                commits.push(Commit {
                    id: id.into(),
                    parents: node["parents"]["nodes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| s(&p["oid"]))
                        .collect(),
                    title: s(&node["messageHeadline"]),
                    author: s(&node["author"]["name"]),
                    at: timestamp(&s(&node["committedDate"])),
                });
            }
            let after = cursors.get(sha).cloned();
            let next = if !list.is_empty() && history["pageInfo"]["hasNextPage"] == true {
                let cursor = history["pageInfo"]["endCursor"]
                    .as_str()
                    .context("Pagination GitHub incomplète")?;
                ensure!(
                    Some(cursor) != after.as_deref(),
                    "La pagination GitHub n’avance plus."
                );
                Some(cursor.to_owned())
            } else {
                None
            };
            pages.push(crate::history::RemotePage {
                sha: sha.clone(),
                after,
                next,
                commits,
            });
        }
        Ok(pages)
    }

    pub fn checks(&self, repo: &str) -> Checks {
        let mut out = Checks::default();
        match self.get(repo, "pulls?state=open&per_page=100") {
            Ok(v) => {
                for p in v.as_array().into_iter().flatten() {
                    out.pulls.push(Link {
                        title: s(&p["title"]),
                        info: format!(
                            "#{}   {} → {}   {}",
                            p["number"],
                            s(&p["head"]["ref"]),
                            s(&p["base"]["ref"]),
                            s(&p["user"]["login"])
                        ),
                        url: s(&p["html_url"]),
                        failed: false,
                    });
                }
            }
            Err(e) => out.errors.push(format!("Pull requests : {e}")),
        }
        match self.get(repo, "actions/runs?per_page=30") {
            Ok(v) => {
                for p in v["workflow_runs"].as_array().into_iter().flatten() {
                    let status = if p["conclusion"].is_null() {
                        s(&p["status"])
                    } else {
                        s(&p["conclusion"])
                    };
                    out.actions.push(Link {
                        title: s(&p["display_title"]),
                        info: format!("{}   {}   {}", s(&p["name"]), s(&p["head_branch"]), status),
                        url: s(&p["html_url"]),
                        failed: matches!(
                            status.as_str(),
                            "failure" | "timed_out" | "action_required"
                        ),
                    });
                }
            }
            Err(e) => out.errors.push(format!("Actions : {e}")),
        }
        out
    }
}
fn s(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_merge_uses_reviewed_sha_and_rechecks_both_refs() {
        use crate::ops::Head;
        let src = Head::new("feature/chat", &"a".repeat(40));
        let dst = Head::new("main", &"b".repeat(40));
        let full = "demo/project";
        let live = Remote {
            full: full.into(),
            heads: [
                (src.name.clone(), src.oid.clone()),
                (dst.name.clone(), dst.oid.clone()),
            ]
            .into(),
            ..Default::default()
        };
        for status in [201, 204, 403, 404, 409, 422, 503] {
            let result = Api::publish_merge(full, &live, &src, &dst, |url, body| {
                assert_eq!(url, "https://api.github.com/repos/demo/project/merges");
                assert_eq!(body["base"], dst.name);
                assert_eq!(body["head"], src.oid);
                Ok(status)
            });
            assert_eq!(result.is_ok(), matches!(status, 201 | 204));
            if status == 409 {
                assert!(result.unwrap_err().to_string().contains("Conflit"));
            }
        }
        for reference in [&src, &dst] {
            let mut changed = live.clone();
            changed.heads.insert(reference.name.clone(), "f".repeat(40));
            assert!(
                Api::publish_merge(full, &changed, &src, &dst, |_, _| panic!(
                    "stale merge must not be sent"
                ))
                .is_err()
            );
        }
    }
    #[test]
    #[ignore = "read-only live test with the authenticated GitHub account"]
    fn remote_history_batch() {
        let api = Api::new(&accounts().unwrap()[0]).unwrap();
        let (_, mut repos) = api.index().unwrap();
        repos.sort_by_key(|r| std::cmp::Reverse(r.heads.len()));
        let r = &repos[0];
        let mut ids = r.heads.values().cloned().collect::<Vec<_>>();
        ids.sort();
        ids.dedup();
        ids.truncate(3);
        let mut next = std::collections::HashMap::new();
        let batch = api.histories(&r.full, &ids, &next, 80).unwrap();
        assert_eq!(batch.len(), ids.len());
        for p in &batch {
            assert_eq!(p.commits[0].id, p.sha);
            assert!(p.commits.len() <= 80);
            if let Some(cursor) = &p.next {
                next.insert(p.sha.clone(), cursor.clone());
            }
        }
        let more = next.keys().cloned().collect::<Vec<_>>();
        if !more.is_empty() {
            let tail = api.histories(&r.full, &more, &next, 25).unwrap();
            assert_eq!(tail.len(), more.len());
            for page in &tail {
                let first = batch.iter().find(|p| p.sha == page.sha).unwrap();
                assert_eq!(page.after, first.next);
                assert!(page.commits.len() <= 25 && !page.commits.is_empty());
                assert!(
                    page.commits
                        .iter()
                        .all(|c| first.commits.iter().all(|p| p.id != c.id))
                );
                println!(
                    "Loaded {} + {} unique commits",
                    first.commits.len(),
                    page.commits.len()
                );
            }
        }
    }
}

#[cfg(test)]
mod account_tests {
    #[test]
    fn no_implicit_github_account() {
        for invalid in ["", "alice\nhost=example.org", "alice@corp"] {
            assert!(super::Api::new(invalid).is_err());
        }
    }

    #[test]
    fn only_display_unique_github_account_names() {
        assert_eq!(
            super::names("  dev-A\nDev-a\n\nother_account\nurl=https://example.org\ninvalid name"),
            ["dev-A", "other_account"]
        );
    }
}
