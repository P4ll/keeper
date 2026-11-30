use super::{Keeper, theme};
use crate::database::DatabaseSettings;
use anyhow::Result;
use chrono::Local;
use iced::alignment::Vertical;
use iced::widget::{button, column, row, rule, scrollable, space, text};
use iced::{Element, Length::Fill};
use rfd::FileDialog;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(super) enum SettingsMessage {
    Back,
    Select,
    Import,
    Export,
}

pub(super) struct Settings {
    database: DatabaseSettings,
    status: Option<std::result::Result<String, String>>,
}

impl Settings {
    pub(super) fn load(dir: PathBuf) -> Result<(Self, Option<Keeper>)> {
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

    pub(super) fn view(&self, active: bool) -> Element<'_, SettingsMessage> {
        let heading = row![
            text("Настройки").size(29),
            space().width(Fill),
            button("К журналу")
                .padding([4, 8])
                .on_press_maybe(active.then_some(SettingsMessage::Back)),
        ]
        .align_y(Vertical::Center);
        let location = column![
            text("Расположение базы").size(17),
            text(self.database.path().display().to_string()).font(theme::MONO),
            text("Keeper записывает операции в этот файл.")
                .size(13)
                .color(theme::MUTED),
            button("Выбрать файл…")
                .padding([4, 8])
                .on_press(SettingsMessage::Select),
        ]
        .spacing(6);
        let import = column![
            text("Импорт базы").size(17),
            text("Открывает отдельную копию базы. Исходный файл и прежняя база сохраняются; данные не объединяются.")
                .size(13)
                .color(theme::MUTED),
            button("Импортировать…").padding([4, 8]).on_press(SettingsMessage::Import),
        ]
        .spacing(6);
        let export = column![
            text("Экспорт базы").size(17),
            text("Сохраняет полную копию SQLite. Укажите имя нового файла.")
                .size(13)
                .color(theme::MUTED),
            button("Экспортировать…")
                .padding([4, 8])
                .on_press_maybe(active.then_some(SettingsMessage::Export)),
        ]
        .spacing(6);
        let mut view = column![
            heading,
            location,
            rule::horizontal(1),
            import,
            rule::horizontal(1),
            export,
        ]
        .padding(18)
        .spacing(12);
        if let Some(status) = &self.status {
            view = view.push(match status {
                Ok(message) => text(message.as_str()),
                Err(error) => text(error.as_str()).style(text::danger),
            });
        }
        scrollable(view).height(Fill).into()
    }

    pub(super) fn update(&mut self, message: SettingsMessage, keeper: &mut Option<Keeper>) {
        match message {
            SettingsMessage::Back => {}
            SettingsMessage::Select => {
                if let Some(path) = FileDialog::new()
                    .set_title("Выбор рабочей базы Keeper")
                    .pick_file()
                {
                    self.status = Some(
                        self.database
                            .select(&path)
                            .map(|(ledger, journal)| {
                                *keeper = Some(Keeper::new(ledger, journal));
                                "Рабочая база изменена.".into()
                            })
                            .map_err(|error| format!("Не удалось открыть базу: {error:#}")),
                    );
                }
            }
            SettingsMessage::Import => {
                if let Some(path) = FileDialog::new()
                    .set_title("Импорт базы Keeper")
                    .pick_file()
                {
                    self.status = Some(
                        self.database
                            .import(&path)
                            .map(|(ledger, journal)| {
                                *keeper = Some(Keeper::new(ledger, journal));
                                "Импортированная копия стала рабочей базой.".into()
                            })
                            .map_err(|error| format!("Не удалось импортировать базу: {error:#}")),
                    );
                }
            }
            SettingsMessage::Export => {
                if let Some(active) = keeper.as_ref()
                    && let Some(path) = FileDialog::new()
                        .set_title("Экспорт базы Keeper")
                        .set_file_name(format!("keeper-{}.sqlite3", Local::now().date_naive()))
                        .add_filter("База SQLite", &["sqlite3"])
                        .save_file()
                {
                    self.status = Some(
                        active
                            .ledger
                            .export(&path)
                            .map(|()| format!("Сохранено: {}", path.display()))
                            .map_err(|error| format!("Не удалось экспортировать базу: {error}")),
                    );
                }
            }
        }
    }
}
