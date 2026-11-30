use super::theme;
use crate::app::{Keeper, settings::Settings};
use chrono::Local;
use iced::alignment::Vertical;
use iced::widget::{button, column, row, rule, scrollable, space, text};
use iced::{Element, Length::Fill};
use rfd::FileDialog;

#[derive(Clone, Debug)]
pub(crate) enum SettingsMessage {
    Back,
    Select,
    Import,
    Export,
}

pub(crate) fn view(settings: &Settings, active: bool) -> Element<'_, SettingsMessage> {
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
        text(settings.path().display().to_string()).font(theme::MONO),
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
    if let Some(status) = &settings.status {
        view = view.push(match status {
            Ok(message) => text(message.as_str()),
            Err(error) => text(error.as_str()).style(text::danger),
        });
    }
    scrollable(view).height(Fill).into()
}

pub(crate) fn update(
    settings: &mut Settings,
    message: SettingsMessage,
    keeper: &mut Option<Keeper>,
) {
    match message {
        SettingsMessage::Back => {}
        SettingsMessage::Select => {
            if let Some(path) = FileDialog::new()
                .set_title("Выбор рабочей базы Keeper")
                .pick_file()
            {
                settings.select(&path, keeper);
            }
        }
        SettingsMessage::Import => {
            if let Some(path) = FileDialog::new()
                .set_title("Импорт базы Keeper")
                .pick_file()
            {
                settings.import(&path, keeper);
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
                settings.export(&path, active);
            }
        }
    }
}
