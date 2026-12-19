use crate::model::{Settings, Snapshot};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;

pub struct Store(Connection);
pub fn folder() -> Result<PathBuf> {
    #[cfg(feature = "qa")]
    if let Some(dir) = std::env::var_os("GITLUNEO_QA") {
        return Ok(PathBuf::from(dir));
    }
    let root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|d| PathBuf::from(d).join(".local/share")))
        .context(tr!(
            "User folder unavailable",
            "Dossier utilisateur indisponible"
        ))?;
    Ok(root.join("GitLuneo"))
}
impl Store {
    pub fn open() -> Result<Self> {
        let dir = folder()?;
        std::fs::create_dir_all(&dir)?;
        let db = Connection::open(dir.join("workspace.sqlite3"))?;
        Self::init(db)
    }
    fn init(db: Connection) -> Result<Self> {
        db.execute_batch("PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS state (id INTEGER PRIMARY KEY, data BLOB NOT NULL);")?;
        Ok(Self(db))
    }
    pub fn save(&self, prefs: &Settings, snapshot: &Snapshot) -> Result<()> {
        let data = serde_json::to_vec(&(prefs, snapshot))?;
        self.0.execute(
            "INSERT OR REPLACE INTO state(id,data) VALUES(1,?1)",
            params![data],
        )?;
        Ok(())
    }
    pub fn load(&self) -> Result<(Settings, Snapshot)> {
        let bytes: Option<Vec<u8>> = self
            .0
            .query_row("SELECT data FROM state WHERE id=1", [], |row| row.get(0))
            .optional()?;
        match bytes {
            None => Ok(Default::default()),
            Some(data) => Ok(serde_json::from_slice(&data)?),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_legacy_preferences_and_changes() {
        let payload=br#"[{"offline":true},{"login":"demo","changes":[{"at":1,"full":"demo/project","branch":"dev","what":"update"}]}]"#;
        let (prefs, snap): (Settings, Snapshot) = serde_json::from_slice(payload).unwrap();
        assert!(prefs.offline && !prefs.compact);
        assert_eq!(prefs.editor, crate::editor::Editor::Cursor);
        assert!(snap.changes[0].tip.is_none());
    }
    #[test]
    fn roundtrip() {
        let db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let (mut prefs, mut snap) = db.load().unwrap();
        snap.login = "demo".into();
        prefs.stars.insert("one/two".into());
        db.save(&prefs, &snap).unwrap();
        let (new, other) = db.load().unwrap();
        assert_eq!(new, prefs);
        assert_eq!(snap.login, other.login);
    }
}
