use crate::model::{Settings, Snapshot};
use anyhow::{Context, Result};
use rusqlite::{Connection, params};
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
        // Row 1 stays readable and writable by 0.5.0. Any full save (including
        // a downgrade, sign-out or reset) atomically supersedes row 2.
        db.execute_batch(
            "PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS state (id INTEGER PRIMARY KEY, data BLOB NOT NULL);
             CREATE TRIGGER IF NOT EXISTS clear_settings_after_save
             AFTER INSERT ON state WHEN NEW.id=1
             BEGIN DELETE FROM state WHERE id=2; END;",
        )?;
        Ok(Self(db))
    }

    /// Keep identity, access changes and repository data in one atomic write.
    pub fn save(&self, prefs: &Settings, snapshot: &Snapshot) -> Result<()> {
        self.put(1, serde_json::to_vec(&(prefs, snapshot))?)
    }

    /// UI preferences change independently of the potentially large workspace.
    pub fn save_settings(&self, prefs: &Settings) -> Result<()> {
        self.put(2, serde_json::to_vec(prefs)?)
    }

    fn put(&self, id: i64, data: Vec<u8>) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO state(id,data) VALUES(?1,?2)",
            params![id, data],
        )?;
        Ok(())
    }

    pub fn load(&self) -> Result<(Settings, Snapshot)> {
        // Read both records in one SQLite snapshot, including first-run settings.
        let mut stmt = self
            .0
            .prepare("SELECT id, data FROM state WHERE id IN (1,2) ORDER BY id")?;
        let mut rows = stmt.query([])?;
        let (mut prefs, mut snap) = (Settings::default(), Snapshot::default());
        while let Some(row) = rows.next()? {
            let bytes = row.get_ref(1)?.as_blob()?;
            if row.get::<_, i64>(0)? == 1 {
                (prefs, snap) = serde_json::from_slice(bytes)?;
            } else {
                let latest: Settings = serde_json::from_slice(bytes)?;
                if latest.account == snap.login {
                    prefs = latest;
                }
            }
        }
        Ok((prefs, snap))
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

    #[test]
    fn old_cache_loads_and_drops_unused_git_directory_on_save() {
        let db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        db.put(1, br#"[{"offline":true},{"locals":[{"path":"work","git_dir":"work/.git","heads":{"main":"abcd"}}]}]"#.to_vec()).unwrap();
        let (prefs, snap) = db.load().unwrap();
        assert_eq!(snap.locals[0].path, PathBuf::from("work"));
        assert_eq!(snap.locals[0].heads["main"], "abcd");
        db.save(&prefs, &snap).unwrap();
        let raw: Vec<u8> =
            db.0.query_row("SELECT data FROM state WHERE id=1", [], |r| r.get(0))
                .unwrap();
        assert!(!String::from_utf8(raw).unwrap().contains("git_dir"));
    }

    #[test]
    fn unrelated_preferences_do_not_cross_accounts() {
        let db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let snap = Snapshot {
            login: "current".into(),
            ..Default::default()
        };
        let current = Settings {
            account: snap.login.clone(),
            offline: true,
            ..Default::default()
        };
        db.save(&current, &snap).unwrap();
        let previous = Settings {
            account: "other".into(),
            stars: ["other/project".into()].into(),
            ..Default::default()
        };
        db.save_settings(&previous).unwrap();
        assert_eq!(db.load().unwrap().0, current);
    }

    #[test]
    fn settings_do_not_rewrite_the_snapshot_or_survive_a_profile_reset() {
        let db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut prefs = Settings {
            compact: true,
            ..Default::default()
        };
        db.save_settings(&prefs).unwrap();
        assert_eq!(db.load().unwrap().0, prefs);
        let snap = Snapshot {
            login: "demo".into(),
            synced: 17,
            ..Default::default()
        };
        prefs.account.clone_from(&snap.login);
        db.save(&prefs, &snap).unwrap();
        db.0.execute_batch(
            "CREATE TRIGGER forbid_write BEFORE INSERT ON state
            WHEN NEW.id=1 BEGIN SELECT RAISE(ABORT,'rewrote workspace'); END;",
        )
        .unwrap();
        prefs.compact = false;
        prefs.alerts.keep_running = true;
        db.save_settings(&prefs).unwrap();
        assert_eq!(db.load().unwrap().0, prefs);
        assert_eq!(db.load().unwrap().1.synced, 17);
        db.0.execute_batch("DROP TRIGGER forbid_write;").unwrap();
        // Exercise the exact SQL used by an older executable with no knowledge of row 2.
        db.0.execute(
            "INSERT OR REPLACE INTO state(id,data) VALUES(1,?1)",
            [br#"[{},{}]"#.as_slice()],
        )
        .unwrap();
        assert_eq!(db.load().unwrap().0, Settings::default());
        assert_eq!(
            db.0.query_row("SELECT count(*) FROM state", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
}
