use super::{Keeper, Removal, format_amount, theme};
use crate::ledger::{Change, Currency};
use iced::widget::{
    button, column, container, pick_list, row, rule, scrollable, text, text::Wrapping, text_input,
};
use iced::{Alignment, Element, Length::Fill};
use std::fmt;

#[derive(Clone, Debug)]
pub(super) enum AccountMessage {
    Name(String),
    OpeningBalance(String),
    Currency(Currency),
    Edit(i64),
    Archive(i64, bool),
    Remove(i64),
    Save,
    Cancel,
}

#[derive(Clone, Copy, PartialEq)]
struct CurrencyOption(Currency);

impl fmt::Display for CurrencyOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.code())
    }
}

impl Keeper {
    pub(super) fn accounts(&self) -> Element<'_, AccountMessage> {
        use AccountMessage as Msg;

        let mut sidebar = column![text("Счета").size(21)].spacing(8).height(Fill);
        if self.journal.accounts.is_empty() {
            sidebar = sidebar.push(text("Создайте счёт, чтобы начать учёт.").color(theme::MUTED));
        } else {
            let mut accounts = column![].spacing(7).width(Fill);
            for account in &self.journal.accounts {
                let mut balance = row![
                    text(format_amount(account.balance))
                        .font(theme::MONO)
                        .size(17),
                    text(account.currency.code()).color(theme::MUTED).size(12)
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                if account.archived {
                    balance = balance.push(text("В архиве").color(theme::MUTED).size(12));
                }

                let action = |label: &'static str, message| {
                    button(text(label).size(12))
                        .style(button::background)
                        .padding([3, 5])
                        .on_press(message)
                };
                let mut actions = row![action("Редактировать", Msg::Edit(account.id))].spacing(4);
                if account.archived {
                    actions = actions.push(action("Вернуть", Msg::Archive(account.id, false)));
                } else if account.has_entries {
                    actions = actions.push(action("В архив", Msg::Archive(account.id, true)));
                }
                if !account.has_entries {
                    actions = actions.push(action("Удалить", Msg::Remove(account.id)));
                }

                accounts = accounts.push(
                    column![
                        container(text(account.name.as_str()).wrapping(Wrapping::None))
                            .width(Fill)
                            .clip(true),
                        balance,
                        actions,
                        rule::horizontal(1)
                    ]
                    .spacing(4),
                );
            }
            sidebar = sidebar.push(scrollable(accounts).height(Fill).spacing(3));
        }

        let editing = self.editing_account.is_some();
        let mut form = column![
            text(if editing {
                "Редактировать счёт"
            } else {
                "Новый счёт"
            })
            .size(17),
            text("Название").size(13),
            text_input("", &self.account_name)
                .padding([4, 8])
                .on_input(Msg::Name)
                .on_submit(Msg::Save)
        ]
        .spacing(5);
        if !editing {
            form = form.push(
                row![
                    text("Валюта").size(13),
                    pick_list(
                        Currency::ALL.map(CurrencyOption),
                        Some(CurrencyOption(self.account_currency)),
                        |option| Msg::Currency(option.0),
                    )
                    .padding([4, 8])
                ]
                .align_y(Alignment::Center)
                .spacing(6),
            );
        }
        let mut actions = row![
            button(if editing {
                "Сохранить"
            } else {
                "Создать счёт"
            })
            .padding([4, 8])
            .on_press(Msg::Save)
        ]
        .spacing(6);
        if editing {
            actions = actions.push(
                button("Отмена")
                    .style(button::secondary)
                    .padding([4, 8])
                    .on_press(Msg::Cancel),
            );
        }
        sidebar
            .push(
                form.push(
                    column![
                        row![
                            text("Начальный остаток").size(13),
                            text(self.account_currency.code())
                                .color(theme::MUTED)
                                .size(12)
                        ]
                        .align_y(Alignment::Center)
                        .spacing(6),
                        text_input("0,00", &self.account_opening_balance)
                            .padding([4, 8])
                            .on_input(Msg::OpeningBalance)
                            .on_submit(Msg::Save),
                        actions
                    ]
                    .spacing(5),
                ),
            )
            .into()
    }

    pub(super) fn update_account(&mut self, message: AccountMessage) {
        match message {
            AccountMessage::Name(value) => self.account_name = value,
            AccountMessage::OpeningBalance(value) => self.account_opening_balance = value,
            AccountMessage::Currency(value) => self.account_currency = value,
            AccountMessage::Edit(id) => {
                if let Some(account) = self
                    .journal
                    .accounts
                    .iter()
                    .find(|account| account.id == id)
                {
                    self.editing_account = Some(id);
                    self.account_name.clone_from(&account.name);
                    self.account_currency = account.currency;
                    self.account_opening_balance =
                        format_amount(i128::from(account.opening_balance));
                    self.error = None;
                }
            }
            AccountMessage::Archive(id, archived) => {
                let result = self.ledger.change(Change::ArchiveAccount(id, archived));
                self.accept(result);
            }
            AccountMessage::Remove(id) => self.removal = Some(Removal::Account(id)),
            AccountMessage::Save => {
                let change = match self.editing_account {
                    Some(id) => {
                        Change::EditAccount(id, &self.account_name, &self.account_opening_balance)
                    }
                    None => Change::AddAccount(
                        &self.account_name,
                        self.account_currency,
                        &self.account_opening_balance,
                    ),
                };
                let result = self.ledger.change(change);
                if self.accept(result) {
                    self.clear_account_form();
                }
            }
            AccountMessage::Cancel => {
                self.clear_account_form();
                self.error = None;
            }
        }
    }

    pub(super) fn clear_account_form(&mut self) {
        self.editing_account = None;
        self.account_name.clear();
        self.account_currency = Currency::default();
        self.account_opening_balance.clear();
    }
}
