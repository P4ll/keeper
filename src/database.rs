use crate::ledger::{Journal, Ledger};
use anyhow::{Result, anyhow};
use std::ffi::OsString;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

const PATH_FILE: &str = "database-path";
type OpenedDatabase = (Ledger, Journal);

pub(crate) struct DatabaseSettings {
    dir: PathBuf,
    path: PathBuf,
}

impl DatabaseSettings {
    pub(crate) fn load(dir: PathBuf) -> Result<(Self, Result<OpenedDatabase>)> {
        let (path, opened) = match fs::read(dir.join(PATH_FILE)) {
            Ok(bytes) => {
                let path = PathBuf::from(OsString::from_vec(bytes));
                let opened = if path.is_absolute() {
                    Ledger::open_existing(&path)
                } else {
                    Err(anyhow!("В настройках указан неверный путь к базе."))
                };
                (path, opened)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let path = dir.join("keeper.sqlite3");
                let opened = Ledger::open(&path).and_then(|mut ledger| {
                    let journal = ledger.read()?;
                    Ok((ledger, journal))
                });
                (path, opened)
            }
            Err(error) => return Err(error.into()),
        };
        Ok((Self { dir, path }, opened))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn select(&mut self, path: &Path) -> Result<OpenedDatabase> {
        let path = fs::canonicalize(path)?;
        let database = Ledger::open_existing(&path)?;
        self.remember(path)?;
        Ok(database)
    }

    pub(crate) fn import(&mut self, source: &Path) -> Result<OpenedDatabase> {
        let mut copy = tempfile::Builder::new()
            .prefix("import-")
            .suffix(".sqlite3")
            .tempfile_in(&self.dir)?;
        let database = Ledger::import(source, copy.path())?;
        self.remember(copy.path().to_path_buf())?;
        copy.disable_cleanup(true);
        Ok(database)
    }

    fn remember(&mut self, path: PathBuf) -> Result<()> {
        let mut settings = tempfile::NamedTempFile::new_in(&self.dir)?;
        settings.write_all(path.as_os_str().as_bytes())?;
        settings.as_file().sync_all()?;
        settings.persist(self.dir.join(PATH_FILE))?;
        self.path = path;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{Change, Currency, Kind};
    use rusqlite::Connection;

    #[test]
    fn database_settings_export_and_import_wal_data_without_overwriting_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (mut settings, opened) = DatabaseSettings::load(dir.path().to_path_buf())?;
        let (mut ledger, _) = opened?;
        let default_path = settings.path.clone();
        let wal = Connection::open(&default_path)?;
        assert_eq!(
            wal.query_row("pragma journal_mode=wal", [], |row| row.get::<_, String>(0))?,
            "wal"
        );
        let account_id = ledger
            .change(Change::AddAccount("Основной", Currency::Rur, "123,45"))?
            .accounts[0]
            .id;
        ledger.change(Change::AddCategory(Kind::Expense, "Доставка"))?;
        ledger.change(Change::AddCategory(Kind::Income, "Неиспользованная категория"))?;
        ledger.change(Change::AddEntry {
            account_id,
            kind: Kind::Expense,
            date: "2026-02-03",
            time: "13:09",
            amount: "23,45",
            category: "Доставка",
        })?;

        let backup = dir.path().join("backup.sqlite3");
        ledger.export(&backup)?;
        ledger.change(Change::AddAccount("Только в оригинале", Currency::Eur, ""))?;
        assert!(ledger.export(&backup).is_err());

        let (mut restored, journal) = settings.import(&backup)?;
        assert_ne!(settings.path(), backup);
        assert_ne!(settings.path(), default_path);
        assert_eq!(journal.accounts.len(), 1);
        assert_eq!(journal.accounts[0].balance, 10_000);
        assert_eq!(journal.entries[0].amount, 2_345);
        assert_eq!(journal.categories[journal.entries[0].category].name, "Доставка");
        assert!(
            journal
                .categories
                .iter()
                .any(|category| category.name == "Неиспользованная категория")
        );
        restored.change(Change::AddAccount("Только в копии", Currency::Usd, ""))?;
        drop(restored);

        let (mut settings, opened) = DatabaseSettings::load(dir.path().to_path_buf())?;
        assert_eq!(opened?.1.accounts[1].name, "Только в копии");
        assert_eq!(settings.select(&backup)?.1.accounts.len(), 1);
        let (_, opened) = DatabaseSettings::load(dir.path().to_path_buf())?;
        assert_eq!(opened?.1.accounts.len(), 1);
        Ok(())
    }

    #[test]
    fn database_settings_rejects_invalid_files_and_recovers_from_missing_database() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (mut settings, opened) = DatabaseSettings::load(dir.path().to_path_buf())?;
        opened?;
        let original = settings.path.clone();
        let invalid = dir.path().join("invalid.sqlite3");
        let incomplete = Connection::open(&invalid)?;
        incomplete.execute_batch(
            "create table accounts (id integer primary key, name text, archived integer);
             create table entries (id integer primary key, account_id integer);",
        )?;
        assert!(settings.select(&invalid).is_err());
        assert!(settings.import(&invalid).is_err());
        assert_eq!(settings.path(), original);
        assert_eq!(
            incomplete.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?,
            0
        );

        let missing = dir.path().join("missing.sqlite3");
        fs::write(dir.path().join(PATH_FILE), missing.as_os_str().as_bytes())?;
        let (mut settings, opened) = DatabaseSettings::load(dir.path().to_path_buf())?;
        assert!(opened.is_err());
        assert!(!missing.exists());
        settings.select(&original)?;
        assert!(DatabaseSettings::load(dir.path().to_path_buf())?.1.is_ok());
        Ok(())
    }
}
