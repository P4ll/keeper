use crate::ledger::report::Report;
use crate::ledger::{Currency, Journal};
use anyhow::{Result, bail};
use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxError};
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

const OPERATIONS: [&str; 7] = [
    "Дата",
    "Время",
    "Счёт",
    "Тип",
    "Категория",
    "Валюта",
    "Сумма",
];
const TOTALS: [&str; 4] = ["Валюта", "Доходы", "Расходы", "Разница"];

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ExportFormat {
    Csv,
    Xlsx,
    Text,
}

impl ExportFormat {
    pub(crate) const ALL: [Self; 3] = [Self::Csv, Self::Xlsx, Self::Text];

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Text => "txt",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Csv => "Таблица CSV (.csv)",
            Self::Xlsx => "Книга Excel (.xlsx)",
            Self::Text => "Текстовый отчёт (.txt)",
        }
    }
}

pub(super) fn save(
    path: &Path,
    format: ExportFormat,
    journal: &Journal,
    report: &Report,
) -> Result<()> {
    if let Some(error) = report.error {
        bail!("{error}");
    }
    if !path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(format.extension()))
    {
        bail!("Укажите имя файла с расширением .{}.", format.extension());
    }
    let folder = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    match format {
        ExportFormat::Csv => csv(temp.as_file_mut(), journal, report)?,
        ExportFormat::Xlsx => xlsx(temp.as_file_mut(), journal, report)?,
        ExportFormat::Text => text(temp.as_file_mut(), journal, report)?,
    }
    temp.persist(path)?;
    Ok(())
}

fn operations<'a>(
    journal: &'a Journal,
    report: &'a Report,
) -> impl Iterator<Item = ([&'a str; 6], Money)> {
    report.rows.iter().map(|&index| {
        let entry = &journal.entries[index];
        let account = &journal.accounts[entry.account];
        let category = &journal.categories[entry.category];
        (
            [
                entry.date.as_str(),
                entry.time.as_deref().unwrap_or_default(),
                account.name.as_str(),
                category.kind.label(),
                category.name.as_str(),
                account.currency.code(),
            ],
            Money(category.kind.signed_amount(entry.amount)),
        )
    })
}

fn totals(report: &Report) -> impl Iterator<Item = (&'static str, [Money; 3])> + '_ {
    Currency::ALL.into_iter().filter_map(|currency| {
        let totals = report.totals(currency)?;
        Some((
            currency.code(),
            [
                Money(totals.income),
                Money(totals.expense),
                Money(totals.income - totals.expense),
            ],
        ))
    })
}

struct Money(i128);

impl fmt::Display for Money {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let amount = self.0.unsigned_abs();
        write!(out, "{sign}{}.{:02}", amount / 100, amount % 100)
    }
}

fn csv(file: &mut File, journal: &Journal, report: &Report) -> Result<()> {
    file.write_all(b"\xEF\xBB\xBF")?;
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(file);
    writer.write_record(OPERATIONS)?;
    let mut amount_text = String::new();
    let mut literals = [String::new(), String::new()];
    for (mut fields, amount) in operations(journal, report) {
        // Quoting CSV fields does not prevent spreadsheets from evaluating formulas.
        for (index, literal) in [2, 4].into_iter().zip(&mut literals) {
            let field = fields[index];
            if field
                .trim_start()
                .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
                || field.starts_with(['\t', '\r', '\n'])
            {
                literal.clear();
                literal.push('\'');
                literal.push_str(field);
                fields[index] = literal;
            }
        }
        amount_text.clear();
        write!(amount_text, "{amount}")?;
        writer.write_record(fields.into_iter().chain([amount_text.as_str()]))?;
    }
    writer.flush()?;
    Ok(())
}

fn text(file: &mut File, journal: &Journal, report: &Report) -> Result<()> {
    let mut writer = BufWriter::new(file);
    writeln!(writer, "Итоги по валютам")?;
    for (currency, [income, expense, balance]) in totals(report) {
        writeln!(
            writer,
            "{currency}: доходы {income}; расходы {expense}; разница {balance}"
        )?;
    }
    writeln!(writer, "\nОперации ({})", report.rows.len())?;
    for ([date, time, account, kind, category, currency], amount) in operations(journal, report) {
        let time = if time.is_empty() { "—" } else { time };
        writeln!(
            writer,
            "{date} {time} | {account:?} | {kind} | {category} | {amount} {currency}"
        )?;
    }
    writer.flush()?;
    Ok(())
}

fn xlsx(file: &mut File, journal: &Journal, report: &Report) -> Result<()> {
    let mut book = Workbook::new();
    let heading = Format::new().set_bold();
    let decimals = Format::new().set_num_format("0.00");
    let sheet = book.add_worksheet();
    sheet.set_name("Операции")?.set_freeze_panes(1, 0)?;
    sheet.write_row_with_format(0, 0, OPERATIONS, &heading)?;
    for (col, width) in [13, 10, 27, 13, 22, 10, 22].into_iter().enumerate() {
        sheet.set_column_width(col as u16, width)?;
    }
    for (row, (fields, amount)) in (1..).zip(operations(journal, report)) {
        sheet.write_row(row, 0, fields)?;
        xlsx_money(sheet, row, 6, amount, &decimals)?;
    }
    let sheet = book.add_worksheet();
    sheet.set_name("Итоги")?;
    sheet.write_row_with_format(0, 0, TOTALS, &heading)?;
    sheet.set_column_range_width(0, 3, 22)?;
    for (row, (currency, amounts)) in (1..).zip(totals(report)) {
        sheet.write_string(row, 0, currency)?;
        for (col, amount) in (1..).zip(amounts) {
            xlsx_money(sheet, row, col, amount, &decimals)?;
        }
    }
    book.save_to_writer(file)?;
    Ok(())
}

fn xlsx_money(
    sheet: &mut Worksheet,
    row: u32,
    col: u16,
    amount: Money,
    decimals: &Format,
) -> Result<(), XlsxError> {
    // Excel preserves only 15 decimal digits. Keep larger values exact as text.
    if amount.0.unsigned_abs() > 999_999_999_999_999 {
        sheet.write_string(row, col, amount.to_string())?;
    } else {
        sheet.write_number_with_format(row, col, amount.0 as f64 / 100.0, decimals)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
