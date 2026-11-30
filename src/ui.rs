mod accounts;
mod analysis;
mod entries;
mod settings;
mod theme;

use self::analysis::AnalysisMessage;
use self::entries::{CATEGORY_INPUT, HISTORY_SCROLL};
use self::settings::SettingsMessage;
use crate::app::{
    Keeper, Removal, accounts::AccountAction, entries::EntryAction, settings::Settings,
};
use anyhow::Result;
use iced::event::{self, Event, Status};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{
    button, center, column, container, mouse_area, opaque, operation, row, rule, space, stack, text,
};
use iced::{Center, Color, Element, Fill, Size, Subscription, Task, window};
use std::{cell::Cell, path::PathBuf};

pub(crate) fn run(dir: PathBuf) -> Result<()> {
    let (settings, keeper) = Settings::load(dir)?;
    let state = Cell::new(Some(App {
        show_settings: keeper.is_none(),
        categories_open: false,
        history_offset: 0.0,
        keeper,
        settings,
    }));
    let app = iced::application(
        move || state.take().expect("Keeper boots once"),
        App::update,
        App::view,
    )
    .title("Keeper")
    .theme(theme::keeper())
    .settings(theme::settings())
    .window(window::Settings {
        size: Size::new(1080.0, 740.0),
        min_size: Some(Size::new(900.0, 630.0)),
        ..Default::default()
    })
    .subscription(App::subscription);
    app.run()?;
    Ok(())
}

#[derive(Clone)]
enum Message {
    Account(AccountAction),
    Entry(EntryAction),
    Analysis(AnalysisMessage),
    Settings(SettingsMessage),
    OpenSettings,
    ConfirmRemoval,
    Dismiss,
    FocusField { backward: bool },
    Refresh,
    ScrollHistory(f32),
}

struct App {
    keeper: Option<Keeper>,
    settings: Settings,
    show_settings: bool,
    categories_open: bool,
    history_offset: f32,
}

impl App {
    fn subscription(&self) -> Subscription<Message> {
        event::listen_with(|event, status, _| match event {
            Event::Window(window::Event::Focused) => Some(Message::Refresh),
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                match key.as_ref() {
                    Key::Named(Named::Escape) => Some(Message::Dismiss),
                    Key::Named(Named::Tab) if status == Status::Ignored => {
                        Some(Message::FocusField {
                            backward: modifiers.shift(),
                        })
                    }
                    _ => None,
                }
            }
            _ => None,
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if self.show_settings {
            match message {
                Message::Settings(SettingsMessage::Back) => {
                    self.show_settings = self.keeper.is_none();
                }
                Message::Settings(message) => {
                    settings::update(&mut self.settings, message, &mut self.keeper);
                }
                _ => {}
            }
            return Task::none();
        }
        let Some(keeper) = &mut self.keeper else {
            return Task::none();
        };
        let modal =
            self.categories_open || keeper.removal.is_some() || keeper.category_name.is_some();
        let mut task = Task::none();
        match message {
            Message::OpenSettings if !modal => {
                self.show_settings = true;
                self.history_offset = 0.0;
            }
            Message::Account(action) if !modal => keeper.update_account(action),
            Message::ScrollHistory(offset) => self.history_offset = offset,
            Message::Entry(action) if !modal || keeper.category_name.is_some() => {
                let was_open = keeper.category_name.is_some();
                keeper.update_entry(action);
                if !was_open && keeper.category_name.is_some() {
                    task = operation::focus(CATEGORY_INPUT);
                }
            }
            Message::Analysis(AnalysisMessage::OpenCategories) if !modal => {
                self.categories_open = true;
            }
            Message::Analysis(AnalysisMessage::CloseCategories) => self.categories_open = false,
            Message::Analysis(AnalysisMessage::Filter(action))
                if !modal || self.categories_open =>
            {
                if keeper.analysis.update(action) {
                    self.history_offset = 0.0;
                    task = operation::snap_to(HISTORY_SCROLL, operation::RelativeOffset::START);
                }
            }
            Message::Analysis(AnalysisMessage::Export(format))
                if !modal || self.categories_open =>
            {
                analysis::export(keeper, format);
            }
            Message::ConfirmRemoval => keeper.confirm_removal(),
            Message::Dismiss => {
                if !keeper.cancel_removal() {
                    if keeper.category_name.is_some() {
                        keeper.update_entry(EntryAction::DismissCategory);
                    } else {
                        self.categories_open = false;
                    }
                }
            }
            Message::FocusField { backward } if !modal => {
                return if backward {
                    operation::focus_previous()
                } else {
                    operation::focus_next()
                };
            }
            _ => {}
        }
        keeper.analysis.refresh(&keeper.journal);
        task
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(keeper) = self.keeper.as_ref().filter(|_| !self.show_settings) else {
            return settings::view(&self.settings, self.keeper.is_some()).map(Message::Settings);
        };
        let journal = stack![journal(keeper, self.history_offset)];
        let dialog = if let Some(removal) = keeper.removal {
            Some(removal_dialog(removal))
        } else if let Some(name) = &keeper.category_name {
            Some(entries::category_form(keeper, name).map(Message::Entry))
        } else if self.categories_open {
            Some(
                analysis::category_filters(&keeper.analysis, &keeper.journal)
                    .map(Message::Analysis),
            )
        } else {
            None
        };
        match dialog {
            Some(dialog) => {
                let backdrop = mouse_area(
                    container(space().width(Fill).height(Fill))
                        .style(|_| container::background(Color::from_rgba(0.0, 0.0, 0.0, 0.32))),
                )
                .on_press(Message::Dismiss);
                let card = container(dialog).padding(18).width(380).style(theme::card);
                journal.push(backdrop).push(center(opaque(card))).into()
            }
            None => journal.into(),
        }
    }
}

fn removal_dialog(removal: Removal) -> Element<'static, Message> {
    column![
        text(match removal {
            Removal::Account(_) => "Удалить счёт?",
            Removal::Entry(_) => "Удалить операцию?",
        })
        .size(21),
        text("Это действие нельзя отменить."),
        row![
            button("Отмена")
                .style(button::secondary)
                .on_press(Message::Dismiss),
            button("Удалить")
                .style(button::danger)
                .on_press(Message::ConfirmRemoval),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .into()
}

fn journal(keeper: &Keeper, history_offset: f32) -> Element<'_, Message> {
    let sidebar = container(accounts::view(keeper).map(Message::Account))
        .width(255)
        .height(Fill)
        .padding(16)
        .style(|_| container::background(theme::SIDEBAR));
    let heading = row![
        text("Журнал").size(29),
        space().width(Fill),
        button("Настройки")
            .style(button::secondary)
            .on_press(Message::OpenSettings),
    ]
    .align_y(Center);
    let entry = container(entries::entry_form(keeper).map(Message::Entry))
        .width(Fill)
        .padding(12)
        .style(theme::card);
    let mut main = column![
        text("Личные финансы").size(12).color(theme::INCOME),
        heading,
        entry,
        analysis::view(&keeper.analysis).map(Message::Analysis),
        rule::horizontal(1).style(theme::divider),
        entries::entries(keeper, history_offset),
    ]
    .spacing(8)
    .padding(18)
    .width(Fill)
    .height(Fill);
    if let Some(error) = keeper
        .error
        .as_deref()
        .filter(|_| keeper.category_name.is_none())
    {
        main = main.push(text(error).color(theme::EXPENSE));
    }
    row![sidebar, main].into()
}
