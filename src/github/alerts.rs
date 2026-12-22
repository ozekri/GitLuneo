//! Optional desktop activity. Reuse the authenticated session without persisting runs.
use super::*;
use reqwest::header::{ETAG, IF_NONE_MATCH};

#[derive(Clone, Debug)]
pub struct Failure {
    pub id: u64,
    pub attempt: u64,
    pub at: i64,
    pub workflow: String,
}

#[derive(Default)]
pub struct FailurePage {
    pub etag: Option<String>,
    pub runs: Vec<Failure>,
}

pub struct Preview {
    pub id: u64,
    pub repo: String,
    pub oid: String,
}

fn failures(page: &Value) -> Result<Vec<Failure>> {
    let list = page["workflow_runs"].as_array().context("Missing runs")?;
    Ok(list
        .iter()
        .filter(|item| item["conclusion"] == "failure")
        .filter_map(|item| {
            let id = item["id"].as_u64()?;
            let at = timestamp(item["updated_at"].as_str()?);
            (id > 0 && at > 0).then(|| Failure {
                id,
                attempt: item["run_attempt"].as_u64().unwrap_or(1),
                at,
                workflow: item["name"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(100)
                    .collect(),
            })
        })
        .collect())
}

impl Api {
    /// One conditional read, only when the user explicitly enables Actions.
    pub(crate) fn failed_runs(
        &self,
        repo: &str,
        etag: Option<&str>,
    ) -> Result<Option<FailurePage>> {
        crate::ops::valid_repo(repo)?;
        let url = format!("https://api.github.com/repos/{repo}/actions/runs");
        let mut req = self
            .client
            .get(url)
            .query(&[
                ("status", "failure"),
                ("per_page", "10"),
                ("exclude_pull_requests", "true"),
            ])
            .timeout(Duration::from_secs(8));
        if let Some(tag) = etag {
            req = req.header(IF_NONE_MATCH, tag);
        }
        let response = req.send()?;
        if response.status() == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        let etag = response
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        Ok(Some(FailurePage {
            etag,
            runs: failures(&decode(response)?)?,
        }))
    }

    /// The mini window sends only visible, GitHub-sourced commit IDs in a
    /// single request. A missing commit should not hide the rest of the feed.
    pub(crate) fn previews(&self, rows: &[Preview]) -> Result<Value> {
        let (query, vars) = preview_query(rows)?;
        self.query(&query, vars)
    }
}

fn preview_query(rows: &[Preview]) -> Result<(String, Value)> {
    ensure!((1..=8).contains(&rows.len()), "Invalid preview size");
    let mut vars = json!({});
    let mut declarations = Vec::new();
    let mut fields = String::new();
    for (i, row) in rows.iter().enumerate() {
        crate::ops::valid_repo(&row.repo)?;
        ensure!(
            row.oid.len() == 40 && row.oid.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid revision"
        );
        let (owner, name) = row.repo.split_once('/').context("Invalid repository")?;
        vars[format!("o{i}")] = json!(owner);
        vars[format!("n{i}")] = json!(name);
        vars[format!("id{i}")] = json!(row.oid);
        declarations.push(format!("$o{i}:String!,$n{i}:String!,$id{i}:GitObjectID!"));
        fields.push_str(&format!("r{i}:repository(owner:$o{i},name:$n{i}){{object(oid:$id{i}){{... on Commit{{additions deletions}}}}}} "));
    }
    Ok((
        format!("query({}){{{fields}}}", declarations.join(",")),
        vars,
    ))
}

pub(crate) fn preview_results(rows: &[Preview], data: Option<&Value>) -> Vec<(u64, LineStats)> {
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let stats = data
                .map(|d| line_stats(&d[format!("r{i}")]["object"]))
                .unwrap_or(LineStats::Unavailable);
            (row.id, stats)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_failed_runs_with_valid_ids_can_be_opened() {
        let page = json!({"workflow_runs":[
            {"id":15,"name":"Build","run_attempt":2,"conclusion":"failure","updated_at":"2026-10-10T12:00:00Z"},
            {"id":16,"conclusion":"success","updated_at":"2026-10-10T12:00:00Z"},
            {"id":-1,"conclusion":"failure","updated_at":"2026-10-10T12:00:00Z"},
            {"conclusion":"failure","id":43}
        ]});
        let rows = failures(&page).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].id, rows[0].attempt), (15, 2));
        assert!(failures(&json!({})).is_err());
    }
    #[test]
    fn preview_is_bounded_and_uses_graphql_variables() {
        let mut p = Preview {
            id: 1,
            repo: "demo/dev".into(),
            oid: "f".repeat(40),
        };
        let rows = std::slice::from_ref(&p);
        let (q, v) = preview_query(rows).unwrap();
        assert!(!q.contains("demo"));
        assert_eq!(v["o0"], "demo");
        let response = json!({"r0":{"object":{"additions":2,"deletions":3}}});
        assert_eq!(
            preview_results(rows, Some(&response))[0].1,
            LineStats::Known {
                added: 2,
                removed: 3
            }
        );
        assert_eq!(preview_results(rows, None)[0].1, LineStats::Unavailable);
        p.oid = "main".into();
        assert!(preview_query(&[p]).is_err());
        assert!(preview_query(&[]).is_err());
    }
}
