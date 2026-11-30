mod accounts;
mod analysis;
mod entries;
mod export;
mod settings;
mod theme;

use self::accounts::AccountMessage;
use self::analysis::{Analysis, AnalysisMessage};
use self::entries::{CATEGORY_INPUT, EntryMessage, HISTORY_SCROLL};
use self::settings::{Settings, SettingsMessage};
use crate::ledger::{Change, Currency, Journal, Kind, Ledger};
use anyhow::Result;
use chrono::Local;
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
    Account(AccountMessage),
    Entry(EntryMessage),
    Analysis(AnalysisMessage),
    Settings(SettingsMessage),
    OpenSettings,
    ConfirmRemoval,
    Dismiss,
    FocusField { backward: bool },
    Refresh,
}

struct App {
    keeper: Option<Keeper>,
    settings: Settings,
    show_settings: bool,
    categories_open: bool,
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
                Message::Settings(message) => self.settings.update(message, &mut self.keeper),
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
                keeper.entry_scroll = None;
            }
            Message::Account(message) if !modal => keeper.update_account(message),
            Message::Entry(message @ EntryMessage::Scroll(_)) => keeper.update_entry(message),
            Message::Entry(message) if !modal || keeper.category_name.is_some() => {
                let was_open = keeper.category_name.is_some();
                keeper.update_entry(message);
                if !was_open && keeper.category_name.is_some() {
                    task = operation::focus(CATEGORY_INPUT);
                }
            }
            Message::Analysis(AnalysisMessage::OpenCategories) if !modal => {
                self.categories_open = true;
            }
            Message::Analysis(AnalysisMessage::CloseCategories) => self.categories_open = false,
            Message::Analysis(message) if !modal || self.categories_open => {
                if keeper.analysis.update(message, &keeper.journal) {
                    keeper.entry_scroll = None;
                    task = operation::snap_to(HISTORY_SCROLL, operation::RelativeOffset::START);
                }
            }
            Message::ConfirmRemoval => keeper.confirm_removal(),
            Message::Dismiss => {
                if keeper.removal.take().is_none() {
                    if keeper.category_name.is_some() {
                        keeper.update_entry(EntryMessage::DismissCategory);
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
            return self
                .settings
                .view(self.keeper.is_some())
                .map(Message::Settings);
        };
        let journal = stack![keeper.view()];
        let dialog = if let Some(removal) = keeper.removal {
            Some(removal.view())
        } else if let Some(name) = &keeper.category_name {
            Some(keeper.category_form(name).map(Message::Entry))
        } else if self.categories_open {
            Some(
                keeper
                    .analysis
                    .category_filters(&keeper.journal)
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

struct Keeper {
    ledger: Ledger,
    journal: Journal,
    analysis: Analysis,
    account_name: String,
    account_currency: Currency,
    account_opening_balance: String,
    editing_account: Option<i64>,
    entry_account: Option<i64>,
    entry_kind: Kind,
    entry_date: String,
    entry_time: String,
    entry_amount: String,
    entry_category: Option<i64>,
    entry_scroll: Option<iced::widget::scrollable::Viewport>,
    category_name: Option<String>,
    removal: Option<Removal>,
    error: Option<String>,
}

#[derive(Clone, Copy)]
enum Removal {
    Account(i64),
    Entry(i64),
}

impl Removal {
    fn view(self) -> Element<'static, Message> {
        column![
            text(match self {
                Self::Account(_) => "Удалить счёт?",
                Self::Entry(_) => "Удалить операцию?",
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
}

impl Keeper {
    fn new(ledger: Ledger, journal: Journal) -> Self {
        let entry_account = first_active_account(&journal);
        let now = Local::now();
        let mut analysis = Analysis::default();
        analysis.refresh(&journal);
        Self {
            ledger,
            journal,
            analysis,
            account_name: String::new(),
            account_currency: Currency::default(),
            account_opening_balance: String::new(),
            editing_account: None,
            entry_account,
            entry_kind: Kind::Expense,
            entry_date: now.format("%Y-%m-%d").to_string(),
            entry_time: now.format("%H:%M").to_string(),
            entry_amount: String::new(),
            entry_category: None,
            entry_scroll: None,
            category_name: None,
            removal: None,
            error: None,
        }
    }

    fn accept(&mut self, result: Result<Journal>) -> bool {
        match result {
            Ok(journal) => {
                if !journal
                    .accounts
                    .iter()
                    .any(|account| !account.archived && Some(account.id) == self.entry_account)
                {
                    self.entry_account = first_active_account(&journal);
                }
                if self
                    .editing_account
                    .is_some_and(|id| !journal.accounts.iter().any(|account| account.id == id))
                {
                    self.clear_account_form();
                }
                self.journal = journal;
                self.analysis.invalidate();
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }

    fn confirm_removal(&mut self) {
        let change = match self.removal.take() {
            Some(Removal::Account(id)) => Change::DeleteAccount(id),
            Some(Removal::Entry(id)) => Change::DeleteEntry(id),
            None => return,
        };
        let result = self.ledger.change(change);
        self.accept(result);
    }

    fn view(&self) -> Element<'_, Message> {
        let sidebar = container(self.accounts().map(Message::Account))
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
        let entry = container(self.entry_form().map(Message::Entry))
            .width(Fill)
            .padding(12)
            .style(theme::card);
        let mut main = column![
            text("Личные финансы").size(12).color(theme::INCOME),
            heading,
            entry,
            self.analysis.view().map(Message::Analysis),
            rule::horizontal(1).style(theme::divider),
            self.entries().map(Message::Entry),
        ]
        .spacing(8)
        .padding(18)
        .width(Fill)
        .height(Fill);
        if let Some(error) = self.error.as_deref().filter(|_| self.category_name.is_none()) {
            main = main.push(text(error).color(theme::EXPENSE));
        }
        row![sidebar, main].into()
    }
}

fn first_active_account(journal: &Journal) -> Option<i64> {
    journal
        .accounts
        .iter()
        .find(|account| !account.archived)
        .map(|account| account.id)
}

fn format_amount(amount: i128) -> String {
    let sign = if amount < 0 { "−" } else { "" };
    let amount = amount.unsigned_abs();
    format!("{sign}{},{:02}", amount / 100, amount % 100)
}
