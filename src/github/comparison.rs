use super::*;
use crate::history::Tip;

fn valid(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

impl Api {
    /// Rank several refs in a single request. Send only known server OIDs,
    /// never a local tip, and discard results if the selected branch moved.
    pub(crate) fn branch_distances(
        &self,
        repo: &str,
        head: &Tip,
        refs: &[Tip],
    ) -> Result<Vec<Option<(usize, usize)>>> {
        crate::ops::valid_repo(repo)?;
        let (owner, name) = repo.split_once('/').context("repository")?;
        ensure!(
            head.online() && valid(&head.oid) && refs.iter().all(|t| t.online() && valid(&t.oid))
        );
        let mut vars =
            json!({"owner":owner,"name":name,"branch":format!("refs/heads/{}",head.name)});
        let mut decl = "query($owner:String!,$name:String!,$branch:String!".to_owned();
        let mut fields = String::new();
        for (i, t) in refs.iter().enumerate() {
            decl.push_str(&format!(",$r{i}:String!"));
            vars[format!("r{i}")] = json!(t.oid);
            fields.push_str(&format!(
                " c{i}:compare(headRef:$r{i}){{aheadBy behindBy headTarget{{oid}}}}"
            ));
        }
        let query = format!(
            "{decl}){{repository(owner:$owner,name:$name){{ref(qualifiedName:$branch){{target{{oid}}{fields}}}}}}}"
        );
        let data = self.query(&query, vars)?;
        distances(&data["repository"]["ref"], head, refs)
    }

    pub(crate) fn common_commit(&self, repo: &str, base: &str, head: &str) -> Result<String> {
        ensure!(valid(base) && valid(head));
        // GitHub attaches the changed files only to the first page.
        let result = self.get(repo, &format!("compare/{base}...{head}?per_page=1&page=2"))?;
        let sha = s(&result["merge_base_commit"]["sha"]);
        ensure!(valid(&sha));
        Ok(sha)
    }
}

fn distances(data: &Value, head: &Tip, refs: &[Tip]) -> Result<Vec<Option<(usize, usize)>>> {
    ensure!(data["target"]["oid"] == head.oid);
    Ok(refs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let c = &data[format!("c{i}")];
            if c["headTarget"]["oid"] != t.oid {
                return None;
            }
            // GitHub's base is our selected branch, so reverse the pair.
            Some((
                c["behindBy"].as_u64()? as usize,
                c["aheadBy"].as_u64()? as usize,
            ))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compares_in_the_selected_direction_and_rejects_moved_refs() {
        let tip = |oid: &str| Tip {
            name: "example".into(),
            source: crate::history::Source::GitHub,
            oid: oid.into(),
        };
        let data =
            json!({"target":{"oid":"h"},"c0":{"headTarget":{"oid":"b"},"aheadBy":27,"behindBy":2}});
        assert_eq!(
            distances(&data, &tip("h"), &[tip("b"), tip("deleted")]).unwrap(),
            [Some((2, 27)), None]
        );
        assert!(distances(&data, &tip("changed"), &[tip("b")]).is_err());
        assert_eq!(
            distances(&data, &tip("h"), &[tip("wrong")]).unwrap(),
            [None]
        );
    }
}
