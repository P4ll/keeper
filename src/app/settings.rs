use super::Keeper;
use crate::database::DatabaseSettings;
use anyhow::Result;
use std::path::{Path, PathBuf};

pub(crate) struct Settings {
    database: DatabaseSettings,
    pub(crate) status: Option<std::result::Result<String, String>>,
}

impl Settings {
    pub(crate) fn load(dir: PathBuf) -> Result<(Self, Option<Keeper>)> {
        let (database, opened) = DatabaseSettings::load(dir)?;
        let (keeper, status) = match opened {
            Ok((ledger, journal)) => (Some(Keeper::new(ledger, journal)), None),
            Err(error) => (
                None,
                Some(Err(format!("Рабочая база недоступна: {error:#}"))),
            ),
        };
        Ok((Self { database, status }, keeper))
    }

    pub(crate) fn path(&self) -> &Path {
        self.database.path()
    }

    pub(crate) fn select(&mut self, path: &Path, keeper: &mut Option<Keeper>) {
        self.status = Some(
            self.database
                .select(path)
                .map(|(ledger, journal)| {
                    *keeper = Some(Keeper::new(ledger, journal));
                    "Рабочая база изменена.".into()
                })
                .map_err(|error| format!("Не удалось открыть базу: {error:#}")),
        );
    }

    pub(crate) fn import(&mut self, path: &Path, keeper: &mut Option<Keeper>) {
        self.status = Some(
            self.database
                .import(path)
                .map(|(ledger, journal)| {
                    *keeper = Some(Keeper::new(ledger, journal));
                    "Импортированная копия стала рабочей базой.".into()
                })
                .map_err(|error| format!("Не удалось импортировать базу: {error:#}")),
        );
    }

    pub(crate) fn export(&mut self, path: &Path, active: &Keeper) {
        self.status = Some(
            active
                .ledger
                .export(path)
                .map(|()| format!("Сохранено: {}", path.display()))
                .map_err(|error| format!("Не удалось экспортировать базу: {error}")),
        );
    }
}
