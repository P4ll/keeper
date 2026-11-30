use super::migrations;
use super::model::{
    Account, Change, Currency, Entry, Journal, Kind, Result, account_name, validate_entry,
};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, params};
use std::path::Path;

pub struct Ledger(Connection);

impl FromSql for Currency {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let code = value.as_str()?;
        Currency::ALL
            .into_iter()
            .find(|currency| currency.code() == code)
            .ok_or_else(|| FromSqlError::Other("Неизвестная валюта счёта.".into()))
    }
}

impl Ledger {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "foreign_keys", true)?;
        migrations::apply(&mut db, migrations::ALL)?;
        Ok(Self(db))
    }

    pub fn read(&mut self) -> Result<Journal> {
        let tx = self.0.transaction()?;
        let journal = Self::read_journal(&tx)?;
        tx.commit()?;
        Ok(journal)
    }

    pub fn change(&mut self, change: Change<'_>) -> Result<Journal> {
        let tx = self.0.transaction()?;
        match change {
            Change::AddAccount(name, currency) => {
                let name = account_name(name)?;
                if tx.execute(
                    "insert into accounts (name, currency) values (?1, ?2) on conflict(name) do nothing",
                    params![name, currency.code()],
                )? == 0
                {
                    return Err("Счёт с таким именем уже существует.".into());
                }
            }
            Change::RenameAccount(id, name) => {
                let name = account_name(name)?;
                if tx.execute(
                    "update or ignore accounts set name = ?1 where id = ?2",
                    params![name, id],
                )? == 0
                {
                    return Err("Счёт не найден или имя уже занято.".into());
                }
            }
            Change::ArchiveAccount(id, archived) => {
                if tx.execute(
                    "update accounts set archived = ?1 where id = ?2",
                    params![archived, id],
                )? == 0
                {
                    return Err("Счёт не найден.".into());
                }
            }
            Change::DeleteAccount(id) => {
                if tx.execute(
                    "delete from accounts where id = ?1
                     and not exists (select 1 from entries where account_id = ?1)",
                    [id],
                )? == 0
                {
                    return Err("Удалить можно только существующий счёт без операций.".into());
                }
            }
            Change::AddEntry {
                account_id,
                kind,
                date,
                amount,
                category,
            } => {
                let (date, amount) = validate_entry(kind, date, amount, category)?;
                if tx.execute(
                    "insert into entries (account_id, date, is_income, category, amount)
                     select id, ?2, ?3, ?4, ?5 from accounts where id = ?1 and archived = 0",
                    params![account_id, date, kind == Kind::Income, category, amount],
                )? == 0
                {
                    return Err("Выберите действующий счёт.".into());
                }
            }
            Change::DeleteEntry(id) => {
                if tx.execute("delete from entries where id = ?1", [id])? == 0 {
                    return Err("Операция не найдена.".into());
                }
            }
        }
        let journal = Self::read_journal(&tx)?;
        tx.commit()?;
        Ok(journal)
    }

    fn read_journal(db: &Connection) -> Result<Journal> {
        let mut journal = Journal::default();
        let mut accounts =
            db.prepare("select id, name, archived, currency from accounts order by id")?;
        let accounts = accounts.query_map([], |row| {
            let currency = row.get(3)?;
            journal.totals_mut(currency);
            Ok(Account {
                id: row.get(0)?,
                name: row.get(1)?,
                currency,
                archived: row.get(2)?,
                balance: 0,
                has_entries: false,
            })
        })?;
        journal.accounts = accounts.collect::<rusqlite::Result<_>>()?;
        let mut entries = db.prepare(
            "select id, account_id, date, is_income, category, amount
             from entries order by date desc, id desc",
        )?;
        let mut rows = entries.query([])?;
        while let Some(row) = rows.next()? {
            let account_id: i64 = row.get(1)?;
            let account_index = journal
                .accounts
                .binary_search_by_key(&account_id, |account| account.id)
                .map_err(|_| "В базе есть операция без счёта.")?;
            let account = &mut journal.accounts[account_index];
            let amount: i64 = row.get(5)?;
            let total = i128::from(amount);
            account.has_entries = true;
            let currency = account.currency;
            let kind = if row.get(3)? {
                account.balance += total;
                journal.totals_mut(currency).income += total;
                Kind::Income
            } else {
                account.balance -= total;
                journal.totals_mut(currency).expense += total;
                Kind::Expense
            };
            journal.entries.push(Entry {
                id: row.get(0)?,
                account: account_index,
                date: row.get(2)?,
                kind,
                category: row.get(4)?,
                amount,
            });
        }
        Ok(journal)
    }
}
