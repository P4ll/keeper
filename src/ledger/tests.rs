use super::{Change, Currency, Kind, Ledger, Result, migrations};
use rusqlite::Connection;
use std::path::Path;

#[test]
fn persists_accounts_and_entries_and_protects_their_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("keeper.sqlite3");
    let mut ledger = Ledger::open(&path)?;
    let journal = ledger.change(Change::AddAccount(" Карта ", Currency::Rur))?;
    let id = journal.accounts[0].id;
    let entry = |kind, date, amount, category| Change::AddEntry {
        account_id: id,
        kind,
        date,
        amount,
        category,
    };
    ledger.change(entry(Kind::Income, "2026-02-01", "120,30", "Зарплата"))?;
    ledger.change(entry(Kind::Expense, "2026-02-02", "20.15", "Продукты"))?;
    assert!(ledger.change(Change::DeleteAccount(id)).is_err());
    ledger.change(Change::RenameAccount(id, "Основной"))?;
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
    let totals = journal.totals(Currency::Rur).unwrap();
    assert_eq!(
        (totals.income, totals.expense, journal.accounts[0].balance),
        (12_030, 2_015, 10_015)
    );
    assert_eq!(&journal.entries[0].category, "Продукты");
    let journal = ledger.change(Change::DeleteEntry(journal.entries[0].id))?;
    assert_eq!(
        (
            journal.totals(Currency::Rur).unwrap().expense,
            journal.accounts[0].balance
        ),
        (0, 12_030)
    );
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
fn rejects_invalid_dates_categories_and_amounts_without_writing() -> Result<()> {
    let mut ledger = Ledger::open(Path::new(":memory:"))?;
    let id = ledger
        .change(Change::AddAccount("Наличные", Currency::Rur))?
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
                    amount,
                    category,
                })
                .is_err(),
            "accepted {date}, {amount}, {category}"
        );
    }
    let journal = ledger.read()?;
    assert!(journal.entries.is_empty());
    assert_eq!(journal.accounts[0].balance, 0);
    Ok(())
}

#[test]
fn upgrades_legacy_databases_to_rur_without_losing_history() -> Result<()> {
    for version in [0, 1] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("keeper.sqlite3");
        let db = Connection::open(&path)?;
        db.execute_batch(include_str!("../../tests/fixtures/ledger_v0.sql"))?;
        db.pragma_update(None, "user_version", version)?;
        drop(db);

        let journal = Ledger::open(&path)?.read()?;
        let account = &journal.accounts[0];
        assert_eq!((account.id, account.name.as_str()), (7, "Старая карта"));
        assert!(account.archived);
        assert_eq!(account.currency, Currency::Rur);
        assert_eq!((journal.entries[0].id, account.balance), (19, 7500));
        assert_eq!(journal.totals(Currency::Rur).unwrap().income, 7500);
        assert_eq!(
            schema_version(&Connection::open(&path)?)?,
            migrations::ALL.len() as i64
        );
    }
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
        let journal = ledger.change(Change::AddAccount(name, currency))?;
        ledger.change(Change::AddEntry {
            account_id: journal.accounts.last().unwrap().id,
            kind,
            date: "2026-02-01",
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
    for (currency, expected) in [
        (Currency::Rur, (10_000, 250)),
        (Currency::Usd, (0, 5_012)),
        (Currency::Eur, (4_012, 0)),
    ] {
        let totals = journal.totals(currency).unwrap();
        assert_eq!((totals.income, totals.expense), expected);
    }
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
    migrations::apply(&mut db, &[first])?;

    assert!(migrations::apply(&mut db, &[first, second, broken]).is_err());
    assert_eq!(schema_version(&db)?, 1);
    let amount_columns: i64 = db.query_row(
        "select count(*) from pragma_table_info('records') where name = 'amount'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(amount_columns, 0);

    migrations::apply(&mut db, &[first, second, third])?;
    migrations::apply(&mut db, &[first, second, third])?;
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
