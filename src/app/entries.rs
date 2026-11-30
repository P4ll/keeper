use super::{Keeper, Removal, format_amount, theme};
use crate::ledger::{Change, Kind};
use chrono::Local;
use iced::widget::{
    Responsive, Row, Space, button, column, container, pick_list, row, scrollable,
    scrollable::Viewport, text, text::Wrapping, text_input,
};
use iced::{Alignment, Element, Length, Length::Fill};
use std::{fmt, ops::Range};

pub(super) const HISTORY_SCROLL: &str = "operation-history";
pub(super) const CATEGORY_INPUT: &str = "category-name";
const ROW_HEIGHT: f32 = 30.0;

#[derive(Clone)]
pub(super) enum EntryMessage {
    Kind(Kind),
    Account(i64),
    Category(i64),
    Date(String),
    Time(String),
    Amount(String),
    Add,
    OpenCategory,
    CategoryName(String),
    AddCategory,
    DismissCategory,
    Remove(i64),
    Scroll(Viewport),
}

#[derive(Clone, Copy, PartialEq)]
struct Choice<'a> {
    id: i64,
    name: &'a str,
}

impl fmt::Display for Choice<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl Keeper {
    pub(super) fn entry_form(&self) -> Element<'_, EntryMessage> {
        use EntryMessage as Msg;

        let kind_button = |kind: Kind| {
            button(kind.label())
                .style(if self.entry_kind == kind {
                    button::primary
                } else {
                    button::secondary
                })
                .padding([4, 8])
                .on_press(Msg::Kind(kind))
        };
        let heading = row![
            text("Новая операция").size(17),
            button("Новая категория…")
                .style(button::secondary)
                .padding([4, 8])
                .on_press(Msg::OpenCategory),
            Space::new().width(Fill),
            kind_button(Kind::Expense),
            kind_button(Kind::Income)
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let Some(account) = self
            .journal
            .accounts
            .iter()
            .find(|item| Some(item.id) == self.entry_account)
        else {
            return column![
                heading,
                text("Создайте или верните из архива счёт, чтобы добавить операцию.")
                    .color(theme::MUTED)
            ]
            .spacing(6)
            .into();
        };
        let accounts = self
            .journal
            .accounts
            .iter()
            .filter(|item| !item.archived)
            .map(|item| Choice {
                id: item.id,
                name: &item.name,
            })
            .collect::<Vec<_>>();
        let categories = self
            .journal
            .categories
            .iter()
            .filter(|item| item.kind == self.entry_kind)
            .map(|item| Choice {
                id: item.id,
                name: &item.name,
            })
            .collect::<Vec<_>>();
        let category = categories
            .iter()
            .copied()
            .find(|item| Some(item.id) == self.entry_category);

        let choices = row![
            column![
                text("Счёт").size(13),
                pick_list(
                    accounts,
                    Some(Choice {
                        id: account.id,
                        name: &account.name
                    }),
                    |item| Msg::Account(item.id)
                )
                .width(Fill)
                .padding([4, 8])
            ]
            .spacing(3),
            column![
                text("Категория").size(13),
                pick_list(categories, category, |item| Msg::Category(item.id))
                    .placeholder("Выберите категорию")
                    .width(Fill)
                    .padding([4, 8])
            ]
            .spacing(3)
        ]
        .spacing(8);

        let fields = row![
            column![
                text("Дата (ГГГГ-ММ-ДД)").size(13),
                text_input("", &self.entry_date)
                    .padding([4, 8])
                    .on_input(Msg::Date)
                    .on_submit(Msg::Add)
            ]
            .spacing(3),
            column![
                text("Время (ЧЧ:ММ)").size(13),
                text_input("", &self.entry_time)
                    .padding([4, 8])
                    .on_input(Msg::Time)
                    .on_submit(Msg::Add)
            ]
            .spacing(3),
            column![
                row![
                    text("Сумма").size(13),
                    text(account.currency.code()).color(theme::MUTED).size(12)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text_input("0,00", &self.entry_amount)
                    .padding([4, 8])
                    .on_input(Msg::Amount)
                    .on_submit(Msg::Add)
            ]
            .spacing(3)
        ]
        .spacing(8);

        column![
            heading,
            choices,
            fields,
            button("Добавить операцию")
                .padding([4, 8])
                .on_press(Msg::Add)
        ]
        .spacing(6)
        .into()
    }

    pub(super) fn category_form<'a>(&'a self, name: &'a str) -> Element<'a, EntryMessage> {
        use EntryMessage as Msg;

        let mut form = column![
            text(match self.entry_kind {
                Kind::Income => "Новая категория дохода",
                Kind::Expense => "Новая категория расхода",
            })
            .size(17),
            text("Название категории").size(13),
            text_input("", name)
                .id(CATEGORY_INPUT)
                .padding([4, 8])
                .on_input(Msg::CategoryName)
                .on_submit(Msg::AddCategory)
        ]
        .spacing(6);
        if let Some(error) = &self.error {
            form = form.push(text(error.as_str()).color(theme::EXPENSE));
        }
        form.push(
            row![
                button("Отмена")
                    .style(button::secondary)
                    .padding([4, 8])
                    .on_press(Msg::DismissCategory),
                button("Добавить категорию")
                    .padding([4, 8])
                    .on_press(Msg::AddCategory)
            ]
            .spacing(6),
        )
        .into()
    }

    pub(super) fn update_entry(&mut self, message: EntryMessage) {
        match message {
            EntryMessage::Kind(kind) => {
                if self.entry_kind != kind {
                    self.entry_kind = kind;
                    self.entry_category = None;
                }
            }
            EntryMessage::Account(id) => self.entry_account = Some(id),
            EntryMessage::Category(id) => self.entry_category = Some(id),
            EntryMessage::Date(value) => self.entry_date = value,
            EntryMessage::Time(value) => self.entry_time = value,
            EntryMessage::Amount(value) => self.entry_amount = value,
            EntryMessage::Add => {
                let Some(account_id) = self.entry_account else {
                    return;
                };
                let category = self
                    .entry_category
                    .and_then(|id| self.journal.category_index(id))
                    .map_or("", |index| self.journal.categories[index].name.as_str());
                let result = self.ledger.change(Change::AddEntry {
                    account_id,
                    kind: self.entry_kind,
                    date: &self.entry_date,
                    time: &self.entry_time,
                    amount: &self.entry_amount,
                    category,
                });
                if self.accept(result) {
                    self.entry_amount.clear();
                    self.entry_time = Local::now().format("%H:%M").to_string();
                }
            }
            EntryMessage::OpenCategory => {
                self.category_name = Some(String::new());
                self.error = None;
            }
            EntryMessage::CategoryName(value) => {
                if let Some(name) = &mut self.category_name {
                    *name = value;
                }
            }
            EntryMessage::AddCategory => {
                let Some(name) = &self.category_name else {
                    return;
                };
                let kind = self.entry_kind;
                let result = self.ledger.change(Change::AddCategory(kind, name));
                let id = result.as_ref().ok().and_then(|journal| {
                    let name = name.trim();
                    journal
                        .categories
                        .iter()
                        .find(|item| item.kind == kind && item.name == name)
                        .map(|item| item.id)
                });
                if self.accept(result) {
                    self.entry_category = id;
                    self.category_name = None;
                }
            }
            EntryMessage::DismissCategory => {
                self.category_name = None;
                self.error = None;
            }
            EntryMessage::Remove(id) => self.removal = Some(Removal::Entry(id)),
            EntryMessage::Scroll(viewport) => self.entry_scroll = Some(viewport),
        }
    }

    pub(super) fn entries(&self) -> Element<'_, EntryMessage> {
        let heading = text("Операции").size(17);
        if self.analysis.report.error.is_some() {
            return heading.into();
        }
        let rows = &self.analysis.report.rows;
        if rows.is_empty() {
            let empty = if self.journal.entries.is_empty() {
                "Здесь появятся добавленные доходы и расходы."
            } else {
                "Нет операций по выбранным фильтрам."
            };
            return column![heading, text(empty).color(theme::MUTED)]
                .spacing(5)
                .into();
        }

        let header = table_row(
            ["Дата и время", "Счёт", "Категория", "Сумма", "Валюта", ""]
                .map(|title| text(title).size(13).color(theme::MUTED).into()),
            24.0,
        );

        column![
            heading,
            header,
            Responsive::new(move |size| self.history_body(rows, size.height))
        ]
        .spacing(4)
        .into()
    }

    fn history_body<'a>(&'a self, rows: &'a [usize], height: f32) -> Element<'a, EntryMessage> {
        let offset = self
            .entry_scroll
            .map_or(0.0, |viewport| viewport.absolute_offset().y);
        let visible = visible_rows(rows.len(), offset, height);
        let mut body = column![Space::new().height(visible.start as f32 * ROW_HEIGHT)].width(Fill);
        for index in visible.clone() {
            let entry = &self.journal.entries[rows[index]];
            let account = &self.journal.accounts[entry.account];
            let category = &self.journal.categories[entry.category];
            let (sign, color) = if category.kind == Kind::Expense {
                ('−', theme::EXPENSE)
            } else {
                ('+', theme::INCOME)
            };
            let line = table_row(
                [
                    row![
                        text(entry.date.as_str()),
                        text(entry.time.as_deref().unwrap_or("—"))
                            .color(theme::MUTED)
                            .size(12)
                    ]
                    .align_y(Alignment::Center)
                    .spacing(5)
                    .into(),
                    text(account.name.as_str()).wrapping(Wrapping::None).into(),
                    text(category.name.as_str()).wrapping(Wrapping::None).into(),
                    text(format!("{sign}{}", format_amount(i128::from(entry.amount))))
                        .font(theme::MONO)
                        .size(13)
                        .color(color)
                        .wrapping(Wrapping::None)
                        .into(),
                    text(account.currency.code()).into(),
                    button(text("Удалить").size(12))
                        .style(button::text)
                        .padding([4, 6])
                        .on_press(EntryMessage::Remove(entry.id))
                        .into(),
                ],
                ROW_HEIGHT,
            );
            let mut band = container(line).width(Fill);
            if index % 2 == 1 {
                band = band.style(|theme: &iced::Theme| {
                    container::background(theme.extended_palette().background.weakest.color)
                });
            }
            body = body.push(band);
        }
        body = body.push(Space::new().height((rows.len() - visible.end) as f32 * ROW_HEIGHT));

        scrollable(body)
            .id(HISTORY_SCROLL)
            .height(Fill)
            .on_scroll(EntryMessage::Scroll)
            .into()
    }
}

fn table_row<'a>(cells: [Element<'a, EntryMessage>; 6], height: f32) -> Row<'a, EntryMessage> {
    let widths = [
        Length::Fixed(126.0),
        Fill,
        Fill,
        Length::Fixed(114.0),
        Length::Fixed(53.0),
        Length::Fixed(67.0),
    ];
    cells.into_iter().zip(widths).fold(
        row![]
            .height(height)
            .width(Fill)
            .padding([0, 12])
            .spacing(7)
            .align_y(Alignment::Center),
        |row, (cell, width)| row.push(container(cell).width(width).clip(true)),
    )
}

fn visible_rows(count: usize, offset: f32, height: f32) -> Range<usize> {
    const OVERSCAN: usize = 4;
    // A viewport can predate a smaller filtered result.
    let offset = offset.clamp(0.0, (count as f32 * ROW_HEIGHT - height).max(0.0));
    let first = (offset / ROW_HEIGHT) as usize;
    let end = ((offset + height) / ROW_HEIGHT).ceil() as usize;
    first.saturating_sub(OVERSCAN)..end.saturating_add(OVERSCAN).min(count)
}

#[cfg(test)]
mod tests {
    use super::visible_rows;

    #[test]
    fn history_virtualization_covers_visible_rows_at_every_boundary() {
        assert_eq!(visible_rows(0, 0.0, 65.0), 0..0);
        assert_eq!(visible_rows(1, 0.0, 65.0), 0..1);
        assert_eq!(visible_rows(10_000, 0.0, 65.0), 0..7);
        assert_eq!(visible_rows(10_000, 315.0, 65.0), 6..17);
        assert_eq!(visible_rows(20, 5_000.0, 65.0), 13..20);
    }
}
