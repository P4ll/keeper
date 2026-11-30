use super::*;
use crate::ledger::report::{Filters, Period};
use crate::ledger::{Change, Kind, Ledger};
use calamine::{Data, Reader, Xlsx, open_workbook};
use chrono::NaiveDate;

#[test]
fn exports_only_matching_operations_and_keeps_totals_and_amounts_exact() -> Result<()> {
    let mut ledger = Ledger::open(Path::new(":memory:"))?;
    let name = "=Резерв, \"USD\"";
    let id = ledger
        .change(Change::AddAccount(name, Currency::Usd, "1000"))?
        .accounts[0]
        .id;
    let category = "=Доставка";
    ledger.change(Change::AddCategory(Kind::Expense, category))?;
    for (date, kind, category, amount) in [
        ("2026-02-04", Kind::Expense, category, "12,34"),
        ("2026-02-03", Kind::Expense, "Кафе", "92233720368547758,07"),
        ("2026-02-03", Kind::Expense, "Табачка", "20"),
        ("2026-02-03", Kind::Income, "Зарплата", "100"),
        ("2026-02-01", Kind::Expense, "Кальянные", "50"),
    ] {
        ledger.change(Change::AddEntry {
            account_id: id,
            kind,
            date,
            time: "09:05",
            amount,
            category,
        })?;
    }
    let journal = ledger.read()?;
    let mut filters = Filters::default();
    filters.period = Period::Custom;
    filters.from = "2026-02-03".into();
    filters.to = "2026-02-04".into();
    filters.kind = Some(Kind::Expense);
    let tobacco = journal
        .categories
        .iter()
        .find(|category| category.kind == Kind::Expense && category.name == "Табачка")
        .unwrap();
    filters.hidden_categories.insert(tobacco.id);
    let mut report = Report::default();
    report.rebuild(&journal, &filters, NaiveDate::MIN);
    let dir = tempfile::tempdir()?;
    let path = |format: ExportFormat| dir.path().join(format!("report.{}", format.extension()));
    for format in ExportFormat::ALL {
        save(&path(format), format, &journal, &report)?;
    }

    let mut reader = csv::Reader::from_path(path(ExportFormat::Csv))?;
    let rows = reader.records().collect::<csv::Result<Vec<_>>>()?;
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0].iter().collect::<Vec<_>>(),
        ["2026-02-04", "09:05", "'=Резерв, \"USD\"", "Расход", "'=Доставка", "USD", "-12.34"]
    );
    assert_eq!(&rows[1][6], "-92233720368547758.07");

    let report_text = std::fs::read_to_string(path(ExportFormat::Text))?;
    assert!(report_text.contains(
        "USD: доходы 0.00; расходы 92233720368547770.41; разница -92233720368547770.41"
    ));
    assert!(report_text.contains("=Доставка"));
    assert!(report_text.contains("-12.34 USD"));
    assert!(!report_text.contains("Табачка"));

    let mut book: Xlsx<_> = open_workbook(path(ExportFormat::Xlsx))?;
    let sheet = book.worksheet_range("Операции")?;
    assert_eq!(sheet.height(), 3);
    assert_eq!(sheet[(1, 2)], Data::String(name.into()));
    assert_eq!(sheet[(1, 4)], Data::String(category.into()));
    assert_eq!(sheet[(1, 6)], Data::Float(-12.34));
    assert_eq!(sheet[(2, 6)], Data::String("-92233720368547758.07".into()));
    let totals = book.worksheet_range("Итоги")?;
    assert_eq!(totals[(1, 0)], Data::String("USD".into()));
    assert_eq!(totals[(1, 2)], Data::String("92233720368547770.41".into()));
    Ok(())
}
