use super::Keeper;
use crate::ledger::{Journal, Ledger, Result};
use chrono::Local;
use eframe::egui;
use rfd::FileDialog;
use std::ffi::OsString;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

const PATH_FILE: &str = "database-path";

pub(super) struct Settings {
    dir: PathBuf,
    path: PathBuf,
    status: Option<std::result::Result<String, String>>,
}

impl Settings {
    pub(super) fn load(dir: PathBuf) -> Result<(Self, Option<Keeper>)> {
        let (path, opened) = match fs::read(dir.join(PATH_FILE)) {
            Ok(bytes) => {
                let path = PathBuf::from(OsString::from_vec(bytes));
                let opened = if path.is_absolute() {
                    Ledger::open_existing(&path).map(|(ledger, journal)| Keeper::new(ledger, journal))
                } else {
                    Err("В настройках указан неверный путь к базе.".into())
                };
                (path, opened)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let path = dir.join("keeper.sqlite3");
                let opened = Ledger::open(&path).and_then(Keeper::open);
                (path, opened)
            }
            Err(error) => return Err(error.into()),
        };
        let (keeper, status) = match opened {
            Ok(keeper) => (Some(keeper), None),
            Err(error) => (None, Some(Err(format!("Рабочая база недоступна: {error}")))),
        };
        Ok((Self { dir, path, status }, keeper))
    }

    fn select(&mut self, path: &Path) -> Result<Keeper> {
        let path = fs::canonicalize(path)?;
        let database = Ledger::open_existing(&path)?;
        self.activate(path, database)
    }

    fn import(&mut self, source: &Path) -> Result<Keeper> {
        let mut copy = tempfile::Builder::new()
            .prefix("import-")
            .suffix(".sqlite3")
            .tempfile_in(&self.dir)?;
        let database = Ledger::import(source, copy.path())?;
        let keeper = self.activate(copy.path().to_path_buf(), database)?;
        copy.disable_cleanup(true);
        Ok(keeper)
    }

    fn activate(&mut self, path: PathBuf, (ledger, journal): (Ledger, Journal)) -> Result<Keeper> {
        let mut settings = tempfile::NamedTempFile::new_in(&self.dir)?;
        settings.write_all(path.as_os_str().as_bytes())?;
        settings.as_file().sync_all()?;
        settings.persist(self.dir.join(PATH_FILE))?;
        self.path = path;
        Ok(Keeper::new(ledger, journal))
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, keeper: &mut Option<Keeper>) -> bool {
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(18))
            .show(ctx, |ui| {
                let back = ui
                    .horizontal(|ui| {
                        ui.heading(egui::RichText::new("Настройки").size(29.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled(keeper.is_some(), egui::Button::new("К журналу"))
                                .clicked()
                        })
                        .inner
                    })
                    .inner;
                ui.add_space(16.0);

                ui.heading("Расположение базы");
                ui.label(egui::RichText::new(self.path.display().to_string()).monospace());
                ui.weak("Keeper записывает операции в этот файл.");
                if ui.button("Выбрать файл…").clicked()
                    && let Some(path) = FileDialog::new()
                        .set_title("Выбор рабочей базы Keeper")
                        .pick_file()
                {
                    self.status = Some(
                        self.select(&path)
                            .map(|next| {
                                *keeper = Some(next);
                                "Рабочая база изменена.".into()
                            })
                            .map_err(|error| format!("Не удалось открыть базу: {error}")),
                    );
                    ctx.request_repaint();
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);
                ui.heading("Импорт базы");
                ui.weak("Открывает отдельную копию базы. Исходный файл и прежняя база сохраняются; данные не объединяются.");
                if ui.button("Импортировать…").clicked()
                    && let Some(path) = FileDialog::new().set_title("Импорт базы Keeper").pick_file()
                {
                    self.status = Some(
                        self.import(&path)
                            .map(|next| {
                                *keeper = Some(next);
                                "Импортированная копия стала рабочей базой.".into()
                            })
                            .map_err(|error| format!("Не удалось импортировать базу: {error}")),
                    );
                    ctx.request_repaint();
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);
                ui.heading("Экспорт базы");
                ui.weak("Сохраняет полную копию SQLite. Укажите имя нового файла.");
                let active = keeper.as_ref();
                if ui
                    .add_enabled(active.is_some(), egui::Button::new("Экспортировать…"))
                    .clicked()
                    && let Some(active) = active
                    && let Some(path) = FileDialog::new()
                        .set_title("Экспорт базы Keeper")
                        .set_file_name(format!("keeper-{}.sqlite3", Local::now().date_naive()))
                        .add_filter("База SQLite", &["sqlite3"])
                        .save_file()
                {
                    self.status = Some(
                        active.ledger.export(&path)
                            .map(|()| format!("Сохранено: {}", path.display()))
                            .map_err(|error| format!("Не удалось экспортировать базу: {error}")),
                    );
                }

                if let Some(status) = &self.status {
                    ui.add_space(12.0);
                    match status {
                        Ok(message) => {
                            ui.label(message);
                        }
                        Err(error) => {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    }
                }
                back
            })
            .inner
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
        let (mut settings, keeper) = Settings::load(dir.path().to_path_buf())?;
        let mut keeper = keeper.unwrap();
        let default_path = settings.path.clone();
        let wal = Connection::open(&default_path)?;
        assert_eq!(
            wal.query_row("pragma journal_mode=wal", [], |row| row.get::<_, String>(0))?,
            "wal"
        );
        let account = keeper
            .ledger
            .change(Change::AddAccount("Основной", Currency::Rur, "123,45"))?
            .accounts[0]
            .id;
        keeper.ledger.change(Change::AddEntry {
            account_id: account,
            kind: Kind::Expense,
            date: "2026-02-03",
            time: "13:09",
            amount: "23,45",
            category: "Продукты",
        })?;

        let backup = dir.path().join("backup.sqlite3");
        keeper.ledger.export(&backup)?;
        keeper.ledger.change(Change::AddAccount("Только в оригинале", Currency::Eur, ""))?;
        assert!(keeper.ledger.export(&backup).is_err());

        let mut restored = settings.import(&backup)?;
        assert_ne!(settings.path, backup);
        assert_ne!(settings.path, default_path);
        assert_eq!(restored.journal.accounts.len(), 1);
        assert_eq!(restored.journal.accounts[0].balance, 10_000);
        assert_eq!(restored.journal.entries[0].amount, 2_345);
        restored
            .ledger
            .change(Change::AddAccount("Только в копии", Currency::Usd, ""))?;
        drop(restored);

        let (mut settings, keeper) = Settings::load(dir.path().to_path_buf())?;
        assert_eq!(keeper.unwrap().journal.accounts[1].name, "Только в копии");
        assert_eq!(settings.select(&backup)?.journal.accounts.len(), 1);
        let (_, keeper) = Settings::load(dir.path().to_path_buf())?;
        assert_eq!(keeper.unwrap().journal.accounts.len(), 1);
        Ok(())
    }

    #[test]
    fn database_settings_rejects_invalid_files_and_recovers_from_missing_database() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (mut settings, _) = Settings::load(dir.path().to_path_buf())?;
        let original = settings.path.clone();
        let invalid = dir.path().join("invalid.sqlite3");
        let incomplete = Connection::open(&invalid)?;
        incomplete.execute_batch(
            "create table accounts (id integer primary key, name text, archived integer);
             create table entries (id integer primary key, account_id integer);",
        )?;
        assert!(settings.select(&invalid).is_err());
        assert!(settings.import(&invalid).is_err());
        assert_eq!(settings.path, original);
        assert_eq!(
            incomplete.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?,
            0
        );

        let missing = dir.path().join("missing.sqlite3");
        fs::write(dir.path().join(PATH_FILE), missing.as_os_str().as_bytes())?;
        let (mut settings, keeper) = Settings::load(dir.path().to_path_buf())?;
        assert!(keeper.is_none());
        assert!(!missing.exists());
        settings.select(&original)?;
        assert!(Settings::load(dir.path().to_path_buf())?.1.is_some());
        Ok(())
    }
}
