use super::theme;
use crate::app::analysis::{Analysis, AnalysisAction};
use crate::app::export::ExportFormat;
use crate::app::{Keeper, format_amount};
use crate::ledger::report::{Period, Totals};
use crate::ledger::{Currency, Journal, Kind};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, checkbox, column, container, pick_list, radio, row, scrollable, space, table, text,
    text_input,
};
use iced::{Element, Length::Fill};
use rfd::FileDialog;
use std::fmt;

#[derive(Clone)]
pub(crate) enum AnalysisMessage {
    Filter(AnalysisAction),
    Export(ExportFormat),
    OpenCategories,
    CloseCategories,
}

pub(crate) fn view(analysis: &Analysis) -> Element<'_, AnalysisMessage> {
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
        pick_list(Period::ALL, Some(analysis.filters.period), |value| {
            AnalysisMessage::Filter(AnalysisAction::Period(value))
        })
        .padding([4, 8]),
    ]
    .spacing(8)
    .align_y(Vertical::Center);
    let dates = (analysis.filters.period == Period::Custom).then(|| {
        row![
            text("С"),
            text_input("ГГГГ-ММ-ДД", &analysis.filters.from)
                .padding([4, 8])
                .width(115)
                .on_input(|value| AnalysisMessage::Filter(AnalysisAction::From(value))),
            text("По"),
            text_input("ГГГГ-ММ-ДД", &analysis.filters.to)
                .padding([4, 8])
                .width(115)
                .on_input(|value| AnalysisMessage::Filter(AnalysisAction::To(value))),
        ]
        .spacing(8)
        .align_y(Vertical::Center)
    });
    let radio_option = |label, value| {
        radio(label, value, Some(analysis.filters.kind), |value| {
            AnalysisMessage::Filter(AnalysisAction::Kind(value))
        })
        .spacing(5)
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
    if let Some(status) = &analysis.export_status {
        view = view.push(match status {
            Ok(message) => text(message.as_str()).size(13).color(theme::MUTED),
            Err(error) => text(error.as_str()).style(text::danger),
        });
    }
    if let Some(error) = analysis.report.error {
        view = view.push(text(error).style(text::danger));
    } else if !analysis.report.rows.is_empty() {
        view = view.push(totals(analysis));
    }
    view.into()
}

fn totals(analysis: &Analysis) -> Element<'_, AnalysisMessage> {
    let income = analysis.filters.shows_kind(Kind::Income);
    let expense = analysis.filters.shows_kind(Kind::Expense);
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
    let rows = Currency::ALL.into_iter().filter_map(|currency| {
        analysis
            .report
            .totals(currency)
            .map(|total| (currency, total))
    });
    table(columns.into_iter().flatten(), rows)
        .padding_x(8)
        .padding_y(2)
        .separator(0)
        .into()
}

pub(crate) fn category_filters<'a>(
    analysis: &'a Analysis,
    journal: &'a Journal,
) -> Element<'a, AnalysisMessage> {
    let mut categories = column![].spacing(6).padding(iced::Padding::ZERO.right(12));
    for (kind, label) in [(Kind::Income, "Доходы"), (Kind::Expense, "Расходы")] {
        if !analysis.filters.shows_kind(kind) {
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
                checkbox(!analysis.filters.hidden_categories.contains(&id))
                    .label(category.name.as_str())
                    .on_toggle(move |visible| {
                        AnalysisMessage::Filter(AnalysisAction::Category(id, visible))
                    }),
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

pub(crate) fn export(keeper: &mut Keeper, format: ExportFormat) {
    if let Some(today) = keeper.analysis.prepare_export(&keeper.journal)
        && let Some(path) = FileDialog::new()
            .set_title("Экспорт аналитики Keeper")
            .set_file_name(format!("keeper-{today}.{}", format.extension()))
            .add_filter(format.label(), &[format.extension()])
            .save_file()
    {
        keeper.analysis.export(format, &keeper.journal, &path);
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
