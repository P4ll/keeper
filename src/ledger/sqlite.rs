use super::migrations;
use super::model::{
    Account, Change, Currency, Entry, Journal, Kind, Result, account_name, opening_balance,
    validate_entry,
};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, MAIN_DB, OpenFlags, params};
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
        Self::configure(&db)?;
        migrations::apply(&mut db, migrations::ALL, |_| Ok(()))?;
        Ok(Self(db))
    }

    pub(crate) fn open_existing(path: &Path) -> Result<(Self, Journal)> {
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        if db.is_readonly(MAIN_DB)? {
            return Err("Для рабочей базы нужен доступ на запись.".into());
        }
        Self::configure(&db)?;
        let tables: i64 = db.query_row(
            "select count(*) from sqlite_schema
             where type = 'table' and name in ('accounts', 'entries')",
            [],
            |row| row.get(0),
        )?;
        if tables != 2 {
            return Err("В файле нет таблиц журнала Keeper.".into());
        }
        let journal = migrations::apply(&mut db, migrations::ALL, Self::read_journal)?;
        Ok((Self(db), journal))
    }

    pub(crate) fn import(source: &Path, destination: &Path) -> Result<(Self, Journal)> {
        let source = Connection::open_with_flags(
            source,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        source.backup(MAIN_DB, destination, None)?;
        let (ledger, journal) = Self::open_existing(destination)?;
        let check: String = ledger
            .0
            .pragma_query_value(None, "quick_check", |row| row.get(0))?;
        if check != "ok" {
            return Err(format!("Проверка целостности базы не пройдена: {check}").into());
        }
        Ok((ledger, journal))
    }

    pub(crate) fn export(&self, path: &Path) -> Result<()> {
        let folder = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let copy = tempfile::NamedTempFile::new_in(folder)?;
        self.0.backup(MAIN_DB, copy.path(), None)?;
        copy.as_file().sync_all()?;
        copy.persist_noclobber(path).map_err(|error| {
            if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                "Файл уже существует. Укажите новое имя.".into()
            } else {
                Box::<dyn std::error::Error>::from(error)
            }
        })?;
        Ok(())
    }

    fn configure(db: &Connection) -> Result<()> {
        db.pragma_update(None, "trusted_schema", false)?;
        db.pragma_update(None, "foreign_keys", true)?;
        Ok(())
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
            Change::AddAccount(name, currency, opening) => {
                let name = account_name(name)?;
                let opening = opening_balance(opening)?;
                if tx.execute(
                    "insert into accounts (name, currency, opening_balance) values (?1, ?2, ?3)
                     on conflict(name) do nothing",
                    params![name, currency.code(), opening],
                )? == 0
                {
                    return Err("Счёт с таким именем уже существует.".into());
                }
            }
            Change::EditAccount(id, name, opening) => {
                let name = account_name(name)?;
                let opening = opening_balance(opening)?;
                if tx.execute(
                    "update or ignore accounts set name = ?1, opening_balance = ?2 where id = ?3",
                    params![name, opening, id],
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
                time,
                amount,
                category,
            } => {
                let (date, time, amount) = validate_entry(kind, date, time, amount, category)?;
                if tx.execute(
                    "insert into entries (account_id, date, is_income, category, amount, time)
                     select id, ?2, ?3, ?4, ?5, ?6 from accounts where id = ?1 and archived = 0",
                    params![account_id, date, kind == Kind::Income, category, amount, time],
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
        let mut accounts = db.prepare(
            "select id, name, archived, currency, opening_balance from accounts order by id",
        )?;
        let accounts = accounts.query_map([], |row| {
            let opening_balance = row.get(4)?;
            Ok(Account {
                id: row.get(0)?,
                name: row.get(1)?,
                currency: row.get(3)?,
                archived: row.get(2)?,
                opening_balance,
                balance: i128::from(opening_balance),
                has_entries: false,
            })
        })?;
        journal.accounts = accounts.collect::<rusqlite::Result<_>>()?;
        let mut entries = db.prepare(
            "select id, account_id, date, is_income, category, amount, time
             from entries order by date desc, time desc, id desc",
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
            let kind = if row.get(3)? {
                account.balance += total;
                Kind::Income
            } else {
                account.balance -= total;
                Kind::Expense
            };
            journal.entries.push(Entry {
                id: row.get(0)?,
                account: account_index,
                date: row.get(2)?,
                time: row.get(6)?,
                kind,
                category: row.get(4)?,
                amount,
            });
        }
        Ok(journal)
    }
}
