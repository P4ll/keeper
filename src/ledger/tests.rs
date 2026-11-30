use super::{Change, Currency, Kind, Ledger, migrations};
use super::report::{Filters, Period, Report};
use anyhow::Result;
use chrono::NaiveDate;
use rusqlite::Connection;
use std::path::Path;

#[test]
fn persists_accounts_and_entries_and_protects_their_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("keeper.sqlite3");
    let mut ledger = Ledger::open(&path)?;
    let journal = ledger.change(Change::AddAccount(" Карта ", Currency::Rur, ""))?;
    let id = journal.accounts[0].id;
    let entry = |kind, date, amount, category| Change::AddEntry {
        account_id: id,
        kind,
        date,
        time: "08:35",
        amount,
        category,
    };
    ledger.change(entry(Kind::Income, "2026-02-01", "120,30", "Зарплата"))?;
    ledger.change(entry(Kind::Expense, "2026-02-02", "20.15", "Продукты"))?;
    assert!(ledger.change(Change::DeleteAccount(id)).is_err());
    ledger.change(Change::EditAccount(id, "Основной", ""))?;
    ledger.change(Change::ArchiveAccount(id, true))?;
    assert!(
        ledger
            .change(entry(Kind::Expense, "2026-02-02", "1", "Кафе"))
            .is_err()
    );
    drop(ledger);
    assert_eq!(
        schema_version(&Connection::open(&path)?)?,
        migrations::ALL.len() as i64
    );

    let mut ledger = Ledger::open(&path)?;
    let journal = ledger.read()?;
    assert_eq!(&journal.accounts[0].name, "Основной");
    assert!(journal.accounts[0].archived);
    assert_eq!(journal.accounts[0].balance, 10_015);
    assert_eq!(journal.entries[0].time.as_deref(), Some("08:35"));
    assert_eq!(journal.categories[journal.entries[0].category].name, "Продукты");
    let journal = ledger.change(Change::DeleteEntry(journal.entries[0].id))?;
    assert_eq!(journal.accounts[0].balance, 12_030);
    assert_eq!(journal.entries[0].amount, 12_030);
    ledger.change(Change::DeleteEntry(journal.entries[0].id))?;
    assert!(
        ledger
            .change(Change::DeleteAccount(id))?
            .accounts
            .is_empty()
    );
    Ok(())
}

#[test]
fn rejects_invalid_dates_times_categories_and_amounts_without_writing() -> Result<()> {
    let mut ledger = Ledger::open(Path::new(":memory:"))?;
    let id = ledger
        .change(Change::AddAccount("Наличные", Currency::Rur, ""))?
        .accounts[0]
        .id;
    for (date, amount, category) in [
        ("2026-02-29", "1", "Кафе"),
        ("2026-2-01", "1", "Кафе"),
        ("2026-02-01", "0", "Кафе"),
        ("2026-02-01", "-1", "Кафе"),
        ("2026-02-01", "1,001", "Кафе"),
        ("2026-02-01", "1,", "Кафе"),
        ("2026-02-01", "92233720368547758.08", "Кафе"),
        ("2026-02-01", "1", ""),
        ("2026-02-01", "1", "Зарплата"),
    ] {
        assert!(
            ledger
                .change(Change::AddEntry {
                    account_id: id,
                    kind: Kind::Expense,
                    date,
                    time: "09:05",
                    amount,
                    category,
                })
                .is_err(),
            "accepted {date}, {amount}, {category}"
        );
    }
    for time in ["", "9:05", "09:5", "12:60", "24:00", "12:30:00"] {
        assert!(
            ledger
                .change(Change::AddEntry {
                    account_id: id,
                    kind: Kind::Expense,
                    date: "2026-02-01",
                    time,
                    amount: "1",
                    category: "Кафе",
                })
                .is_err(),
            "accepted time {time:?}"
        );
    }
    let journal = ledger.read()?;
    assert!(journal.entries.is_empty());
    assert_eq!(journal.accounts[0].balance, 0);
    Ok(())
}

#[test]
fn creates_categories_for_each_kind_without_duplicates() -> Result<()> {
    let mut ledger = Ledger::open(Path::new(":memory:"))?;
    let account_id = ledger
        .change(Change::AddAccount("Карта", Currency::Rur, ""))?
        .accounts[0]
        .id;
    assert!(
        ledger
            .change(Change::AddCategory(Kind::Expense, " \t "))
            .is_err()
    );
    assert!(
        ledger
            .change(Change::AddCategory(Kind::Expense, "Платёж\nбанка"))
            .is_err()
    );
    ledger.change(Change::AddCategory(Kind::Expense, "  Комиссия  "))?;
    assert!(
        ledger
            .change(Change::AddCategory(Kind::Expense, "Комиссия"))
            .is_err()
    );

    let entry = |kind| Change::AddEntry {
        account_id,
        kind,
        date: "2026-02-01",
        time: "09:05",
        amount: "5",
        category: "Комиссия",
    };
    assert!(ledger.change(entry(Kind::Income)).is_err());
    ledger.change(entry(Kind::Expense))?;
    ledger.change(Change::AddCategory(Kind::Income, "Комиссия"))?;
    let journal = ledger.change(entry(Kind::Income))?;
    let income = &journal.categories[journal.entries[0].category];
    let expense = &journal.categories[journal.entries[1].category];
    assert_eq!(
        (income.name.as_str(), expense.name.as_str()),
        ("Комиссия", "Комиссия")
    );
    assert!(income.kind == Kind::Income && expense.kind == Kind::Expense);
    assert_ne!(income.id, expense.id);
    assert_eq!(journal.accounts[0].balance, 0);
    Ok(())
}

#[test]
fn upgrades_legacy_databases_without_inventing_entry_times() -> Result<()> {
    for version in 0_i64..=4 {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("keeper.sqlite3");
        let mut db = Connection::open(&path)?;
        db.execute_batch(include_str!("../../tests/fixtures/ledger_v0.sql"))?;
        db.execute(
            "insert into entries (id, account_id, date, is_income, category, amount)
             values (50, 7, '2026-02-01', 1, 'Зарплата', 500)",
            [],
        )?;
        db.execute("delete from entries where id = 50", [])?;
        db.pragma_update(None, "user_version", version.min(1))?;
        if version >= 2 {
            migrations::apply(&mut db, &migrations::ALL[..version as usize], |_| Ok(()))?;
        }
        drop(db);

        let mut ledger = Ledger::open(&path)?;
        let journal = ledger.read()?;
        let account = &journal.accounts[0];
        assert_eq!((account.id, account.name.as_str()), (7, "Старая карта"));
        assert!(account.archived);
        assert_eq!(account.currency, Currency::Rur);
        assert_eq!(account.opening_balance, 0);
        assert_eq!((journal.entries[0].id, account.balance), (19, 7500));
        assert_eq!(journal.entries[0].date, "2026-02-01");
        assert_eq!(journal.entries[0].time, None);
        assert_eq!(
            journal.categories[journal.entries[0].category].name,
            "Бонус за проект"
        );
        assert_eq!(
            schema_version(&Connection::open(&path)?)?,
            migrations::ALL.len() as i64
        );
        ledger.change(Change::ArchiveAccount(7, false))?;
        let journal = ledger.change(Change::AddEntry {
            account_id: 7,
            kind: Kind::Income,
            date: "2026-02-02",
            time: "09:05",
            amount: "5",
            category: "Бонус за проект",
        })?;
        assert_eq!(journal.entries[0].id, 51);
    }
    Ok(())
}

#[test]
fn edits_the_opening_balance_without_recording_an_operation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("keeper.sqlite3");
    let mut ledger = Ledger::open(&path)?;
    let journal = ledger.change(Change::AddAccount("Карта", Currency::Usd, "20,05"))?;
    let id = journal.accounts[0].id;
    assert_eq!(journal.accounts[0].balance, 2_005);
    ledger.change(Change::AddEntry {
        account_id: id,
        kind: Kind::Expense,
        date: "2026-02-02",
        time: "09:05",
        amount: "1,15",
        category: "Кафе",
    })?;

    let journal = ledger.change(Change::EditAccount(id, "Резерв", "−2.50"))?;
    assert_eq!(journal.accounts[0].balance, -365);
    for invalid in ["1,001", "92233720368547758.08", "-92233720368547758,09"] {
        assert!(
            ledger
                .change(Change::EditAccount(id, "Другое имя", invalid))
                .is_err()
        );
    }
    drop(ledger);

    let journal = Ledger::open(&path)?.read()?;
    let account = &journal.accounts[0];
    assert_eq!(account.name, "Резерв");
    assert_eq!(
        (account.currency, account.opening_balance, account.balance),
        (Currency::Usd, -250, -365)
    );
    assert_eq!(journal.entries.len(), 1);
    let mut report = Report::default();
    report.rebuild(&journal, &Filters::default(), NaiveDate::MIN);
    let totals = report.totals(Currency::Usd).unwrap();
    assert_eq!((totals.income, totals.expense), (0, 115));
    Ok(())
}

#[test]
fn sorts_same_day_entries_by_time_after_reopening() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("keeper.sqlite3");
    let mut ledger = Ledger::open(&path)?;
    let account_id = ledger
        .change(Change::AddAccount("Карта", Currency::Rur, ""))?
        .accounts[0]
        .id;
    for (date, time) in [
        ("2026-02-02", " 23:59 "),
        ("2026-02-02", "00:00"),
        ("2026-02-01", "23:59"),
    ] {
        ledger.change(Change::AddEntry {
            account_id,
            kind: Kind::Expense,
            date,
            time,
            amount: "1",
            category: "Кафе",
        })?;
    }
    drop(ledger);
    let journal = Ledger::open(&path)?.read()?;
    let ordered: Vec<_> = journal
        .entries
        .iter()
        .map(|entry| (entry.date.as_str(), entry.time.as_deref()))
        .collect();
    assert_eq!(
        ordered,
        [
            ("2026-02-02", Some("23:59")),
            ("2026-02-02", Some("00:00")),
            ("2026-02-01", Some("23:59")),
        ]
    );
    Ok(())
}

#[test]
fn keeps_balances_and_totals_separate_by_currency() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("keeper.sqlite3");
    let mut ledger = Ledger::open(&path)?;
    for (name, currency, kind, amount, category) in [
        ("Карта", Currency::Rur, Kind::Income, "100", "Зарплата"),
        ("Касса", Currency::Rur, Kind::Expense, "2.50", "Кафе"),
        ("Доллары", Currency::Usd, Kind::Expense, "50.12", "Кафе"),
        ("Евро", Currency::Eur, Kind::Income, "40.12", "Подарки"),
    ] {
        let journal = ledger.change(Change::AddAccount(name, currency, ""))?;
        ledger.change(Change::AddEntry {
            account_id: journal.accounts.last().unwrap().id,
            kind,
            date: "2026-02-01",
            time: "09:05",
            amount,
            category,
        })?;
    }
    drop(ledger);

    let journal = Ledger::open(&path)?.read()?;
    for (account, expected) in journal.accounts.iter().zip([
        (Currency::Rur, 10_000),
        (Currency::Rur, -250),
        (Currency::Usd, -5_012),
        (Currency::Eur, 4_012),
    ]) {
        assert_eq!((account.currency, account.balance), expected);
    }
    let mut report = Report::default();
    report.rebuild(&journal, &Filters::default(), NaiveDate::MIN);
    for (currency, expected) in [
        (Currency::Rur, (10_000, 250)),
        (Currency::Usd, (0, 5_012)),
        (Currency::Eur, (4_012, 0)),
    ] {
        let totals = report.totals(currency).unwrap();
        assert_eq!((totals.income, totals.expense), expected);
    }
    Ok(())
}

#[test]
fn filters_date_kind_and_category_before_summing_by_currency() -> Result<()> {
    let mut ledger = Ledger::open(Path::new(":memory:"))?;
    let rur = ledger
        .change(Change::AddAccount("Карта", Currency::Rur, ""))?
        .accounts[0]
        .id;
    let usd = ledger
        .change(Change::AddAccount("Доллары", Currency::Usd, ""))?
        .accounts[1]
        .id;
    for (account_id, date, kind, category, amount) in [
        (rur, "2026-01-31", Kind::Expense, "Кафе", "100"),
        (rur, "2026-02-01", Kind::Expense, "Кафе", "10"),
        (rur, "2026-02-02", Kind::Income, "Другое", "50"),
        (rur, "2026-02-02", Kind::Expense, "Другое", "20"),
        (usd, "2026-02-03", Kind::Expense, "Кафе", "5"),
        (usd, "2026-02-04", Kind::Expense, "Кафе", "200"),
    ] {
        ledger.change(Change::AddEntry {
            account_id,
            kind,
            date,
            time: "09:05",
            category,
            amount,
        })?;
    }
    let journal = ledger.read()?;
    let today = NaiveDate::from_ymd_opt(2026, 2, 3).unwrap();
    let mut filters = Filters::default();
    filters.period = Period::Custom;
    filters.from = "2026-02-01".into();
    filters.to = "2026-02-03".into();
    let expense_other = journal
        .categories
        .iter()
        .find(|category| category.kind == Kind::Expense && category.name == "Другое")
        .unwrap();
    filters.hidden_categories.insert(expense_other.id);

    let mut report = Report::default();
    report.rebuild(&journal, &filters, today);
    let rur = report.totals(Currency::Rur).unwrap();
    assert_eq!((rur.income, rur.expense), (5_000, 1_000));
    assert_eq!(report.totals(Currency::Usd).unwrap().expense, 500);

    filters.kind = Some(Kind::Expense);
    report.rebuild(&journal, &filters, today);
    let dates: Vec<_> = report.rows.iter().map(|&row| journal.entries[row].date.as_str()).collect();
    assert_eq!(dates, ["2026-02-03", "2026-02-01"]);
    let rur = report.totals(Currency::Rur).unwrap();
    assert_eq!((rur.income, rur.expense), (0, 1_000));
    assert_eq!(report.totals(Currency::Usd).unwrap().expense, 500);

    filters.kind = Some(Kind::Income);
    report.rebuild(&journal, &filters, today);
    assert_eq!(
        journal.categories[journal.entries[report.rows[0]].category].name,
        "Другое"
    );
    assert_eq!(report.totals(Currency::Rur).unwrap().income, 5_000);
    assert!(report.totals(Currency::Usd).is_none());

    filters.from = "2026-02-04".into();
    report.rebuild(&journal, &filters, today);
    assert!(report.error.is_some());
    assert!(report.rows.is_empty());
    assert!(report.totals(Currency::Rur).is_none());
    Ok(())
}

#[test]
fn applies_only_pending_migrations_and_rolls_back_the_whole_upgrade_on_failure() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    let first =
        "create table records (id integer primary key); insert into records values (1);";
    let second = "alter table records add column amount integer not null default 0;";
    let broken = "update records set amount = 9000; alter table missing rename to unused;";
    let third = "update records set amount = 7500 where id = 1;";
    migrations::apply(&mut db, &[first], |_| Ok(()))?;

    assert!(migrations::apply(&mut db, &[first, second, broken], |_| Ok(())).is_err());
    assert_eq!(schema_version(&db)?, 1);
    let amount_columns: i64 = db.query_row(
        "select count(*) from pragma_table_info('records') where name = 'amount'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(amount_columns, 0);

    migrations::apply(&mut db, &[first, second, third], |_| Ok(()))?;
    migrations::apply(&mut db, &[first, second, third], |_| Ok(()))?;
    let amount: i64 = db.query_row("select amount from records where id = 1", [], |row| {
        row.get(0)
    })?;
    assert_eq!(amount, 7500);
    assert_eq!(schema_version(&db)?, 3);
    Ok(())
}

#[test]
fn rejects_a_database_from_a_newer_version() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("keeper.sqlite3");
    let db = Connection::open(&path)?;
    let newer_version = migrations::ALL.len() as i64 + 1;
    db.pragma_update(None, "user_version", newer_version)?;

    assert!(Ledger::open(&path).is_err());
    assert_eq!(schema_version(&db)?, newer_version);
    Ok(())
}

fn schema_version(db: &Connection) -> rusqlite::Result<i64> {
    db.pragma_query_value(None, "user_version", |row| row.get(0))
}
