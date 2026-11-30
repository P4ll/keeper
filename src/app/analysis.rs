use super::export::{self, ExportFormat};
use super::{format_amount, theme};
use crate::ledger::report::{Filters, Period, Report, Totals};
use crate::ledger::{Currency, Journal, Kind};
use chrono::{Local, NaiveDate};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, checkbox, column, container, pick_list, radio, row, scrollable, space, table, text,
    text_input,
};
use iced::{Element, Length::Fill};
use rfd::FileDialog;
use std::{fmt, mem};

#[derive(Clone)]
pub(super) enum AnalysisMessage {
    Period(Period),
    From(String),
    To(String),
    Kind(Option<Kind>),
    Category(i64, bool),
    Export(ExportFormat),
    OpenCategories,
    CloseCategories,
}

#[derive(Default)]
pub(super) struct Analysis {
    filters: Filters,
    pub(super) report: Report,
    as_of: Option<NaiveDate>,
    export_status: Option<Result<String, String>>,
}

impl Analysis {
    pub(super) fn invalidate(&mut self) {
        self.as_of = None;
    }

    pub(super) fn refresh(&mut self, journal: &Journal) {
        let today = Local::now().date_naive();
        if self.as_of != Some(today) {
            self.report.rebuild(journal, &self.filters, today);
            self.as_of = Some(today);
        }
    }

    pub(super) fn update(&mut self, message: AnalysisMessage, journal: &Journal) -> bool {
        let changed = match message {
            AnalysisMessage::Period(value) => {
                mem::replace(&mut self.filters.period, value) != value
            }
            AnalysisMessage::From(value) => {
                mem::replace(&mut self.filters.from, value) != self.filters.from
            }
            AnalysisMessage::To(value) => {
                mem::replace(&mut self.filters.to, value) != self.filters.to
            }
            AnalysisMessage::Kind(value) => mem::replace(&mut self.filters.kind, value) != value,
            AnalysisMessage::Category(id, true) => self.filters.hidden_categories.remove(&id),
            AnalysisMessage::Category(id, false) => self.filters.hidden_categories.insert(id),
            AnalysisMessage::Export(format) => {
                self.export(format, journal);
                false
            }
            AnalysisMessage::OpenCategories | AnalysisMessage::CloseCategories => false,
        };
        if changed {
            self.invalidate();
        }
        changed
    }

    fn export(&mut self, format: ExportFormat, journal: &Journal) {
        self.refresh(journal);
        self.export_status = None;
        let today = self.as_of.expect("report refreshed");
        if self.report.error.is_none()
            && let Some(path) = FileDialog::new()
                .set_title("Экспорт аналитики Keeper")
                .set_file_name(format!("keeper-{today}.{}", format.extension()))
                .add_filter(format.label(), &[format.extension()])
                .save_file()
        {
            self.export_status = Some(
                export::save(&path, format, journal, &self.report)
                    .map(|()| {
                        let name = path
                            .file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy();
                        format!("Сохранено: {name}")
                    })
                    .map_err(|error| format!("Не удалось экспортировать: {error}")),
            );
        }
    }

    pub(super) fn view(&self) -> Element<'_, AnalysisMessage> {
        let header = row![
            text("Аналитика").size(17),
            space().width(Fill),
            pick_list(
                ExportFormat::ALL,
                None::<ExportFormat>,
                AnalysisMessage::Export,
            )
            .placeholder("Экспорт…")
            .padding([4, 8]),
        ]
        .align_y(Vertical::Center);
        let period = row![
            text("Период"),
            pick_list(
                Period::ALL,
                Some(self.filters.period),
                AnalysisMessage::Period
            )
            .padding([4, 8]),
        ]
        .spacing(8)
        .align_y(Vertical::Center);
        let dates = (self.filters.period == Period::Custom).then(|| {
            row![
                text("С"),
                text_input("ГГГГ-ММ-ДД", &self.filters.from)
                    .padding([4, 8])
                    .width(115)
                    .on_input(AnalysisMessage::From),
                text("По"),
                text_input("ГГГГ-ММ-ДД", &self.filters.to)
                    .padding([4, 8])
                    .width(115)
                    .on_input(AnalysisMessage::To),
            ]
            .spacing(8)
            .align_y(Vertical::Center)
        });
        let radio_option = |label, value| {
            radio(label, value, Some(self.filters.kind), AnalysisMessage::Kind).spacing(5)
        };
        let kinds = row![
            radio_option("Доходы и расходы", None),
            radio_option("Только доходы", Some(Kind::Income)),
            radio_option("Только расходы", Some(Kind::Expense)),
            button("Категории")
                .padding([4, 8])
                .on_press(AnalysisMessage::OpenCategories),
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .wrap();

        let mut view = column![header, period].spacing(6);
        if let Some(dates) = dates {
            view = view.push(dates);
        }
        view = view.push(kinds);
        if let Some(status) = &self.export_status {
            view = view.push(match status {
                Ok(message) => text(message.as_str()).size(13).color(theme::MUTED),
                Err(error) => text(error.as_str()).style(text::danger),
            });
        }
        if let Some(error) = self.report.error {
            view = view.push(text(error).style(text::danger));
        } else if !self.report.rows.is_empty() {
            view = view.push(self.totals());
        }
        view.into()
    }

    fn totals(&self) -> Element<'_, AnalysisMessage> {
        let income = self.filters.shows_kind(Kind::Income);
        let expense = self.filters.shows_kind(Kind::Expense);
        let columns = [
            Some(table::column(
                text("Валюта").size(13),
                |(currency, _): (Currency, &Totals)| text(currency.code()),
            )),
            income.then(|| {
                table::column(
                    text("Доходы").size(13).color(theme::MUTED),
                    |(_, totals): (_, &Totals)| {
                        text(format_amount(totals.income))
                            .font(theme::MONO)
                            .color(theme::INCOME)
                    },
                )
                .align_x(Horizontal::Right)
            }),
            expense.then(|| {
                table::column(
                    text("Расходы").size(13).color(theme::MUTED),
                    |(_, totals): (_, &Totals)| {
                        text(format_amount(totals.expense))
                            .font(theme::MONO)
                            .color(theme::EXPENSE)
                    },
                )
                .align_x(Horizontal::Right)
            }),
            (income && expense).then(|| {
                table::column(
                    text("Разница").size(13).color(theme::MUTED),
                    |(_, totals): (_, &Totals)| {
                        text(format_amount(totals.income - totals.expense)).font(theme::MONO)
                    },
                )
                .align_x(Horizontal::Right)
            }),
        ];
        let rows = Currency::ALL
            .into_iter()
            .filter_map(|currency| self.report.totals(currency).map(|total| (currency, total)));
        table(columns.into_iter().flatten(), rows)
            .padding_x(8)
            .padding_y(2)
            .separator(0)
            .into()
    }

    pub(super) fn category_filters<'a>(
        &'a self,
        journal: &'a Journal,
    ) -> Element<'a, AnalysisMessage> {
        let mut categories = column![].spacing(6).padding(iced::Padding::ZERO.right(12));
        for (kind, label) in [(Kind::Income, "Доходы"), (Kind::Expense, "Расходы")] {
            if !self.filters.shows_kind(kind) {
                continue;
            }
            categories = categories.push(text(label).size(13).color(theme::MUTED));
            for category in journal
                .categories
                .iter()
                .filter(|category| category.kind == kind)
            {
                let id = category.id;
                categories = categories.push(
                    checkbox(!self.filters.hidden_categories.contains(&id))
                        .label(category.name.as_str())
                        .on_toggle(move |visible| AnalysisMessage::Category(id, visible)),
                );
            }
        }
        column![
            text("Категории").size(17),
            container(scrollable(categories)).max_height(280),
            button("Закрыть")
                .padding([4, 8])
                .on_press(AnalysisMessage::CloseCategories),
        ]
        .spacing(10)
        .width(320)
        .into()
    }
}

impl fmt::Display for Period {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl fmt::Display for ExportFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl PartialEq for ExportFormat {
    fn eq(&self, other: &Self) -> bool {
        mem::discriminant(self) == mem::discriminant(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_updates_invalidate_the_report_only_when_changed() {
        let journal = Journal::default();
        let mut analysis = Analysis::default();
        analysis.refresh(&journal);

        assert!(!analysis.update(AnalysisMessage::Period(Period::All), &journal));
        assert!(analysis.as_of.is_some());
        assert!(analysis.update(AnalysisMessage::Period(Period::Custom), &journal));
        assert!(analysis.as_of.is_none());
        analysis.refresh(&journal);
        assert!(analysis.report.error.is_some());

        assert!(analysis.update(AnalysisMessage::From("2026-01-01".into()), &journal));
        assert!(analysis.update(AnalysisMessage::To("2026-01-01".into()), &journal));
        analysis.refresh(&journal);
        assert!(analysis.report.error.is_none());
    }
}
