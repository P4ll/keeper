use chrono::NaiveDate;
use rusqlite::{Connection, params};
use std::{error::Error, path::Path};

pub type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Income,
    Expense,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Income => "Доход",
            Self::Expense => "Расход",
        }
    }

    pub fn categories(self) -> &'static [&'static str] {
        match self {
            Self::Income => &["Зарплата", "Подработка", "Подарки", "Другое"],
            Self::Expense => &[
                "Продукты",
                "Кафе",
                "Транспорт",
                "Жильё",
                "Здоровье",
                "Покупки",
                "Досуг",
                "Другое",
            ],
        }
    }
}

pub struct Account {
    pub id: i64,
    pub name: String,
    pub archived: bool,
    pub balance: i128,
    pub has_entries: bool,
}

pub struct Entry {
    pub id: i64,
    pub account: usize,
    pub date: String,
    pub kind: Kind,
    pub category: String,
    pub amount: i64,
}

#[derive(Default)]
pub struct Journal {
    pub accounts: Vec<Account>,
    pub entries: Vec<Entry>,
    pub income: i128,
    pub expense: i128,
}

pub enum Change<'a> {
    AddAccount(&'a str),
    RenameAccount(i64, &'a str),
    ArchiveAccount(i64, bool),
    DeleteAccount(i64),
    AddEntry {
        account_id: i64,
        kind: Kind,
        date: &'a str,
        amount: &'a str,
        category: &'a str,
    },
    DeleteEntry(i64),
}

pub struct Ledger(Connection);

impl Ledger {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
             BEGIN;
             CREATE TABLE IF NOT EXISTS accounts (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL UNIQUE,
                 archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1))
             );
             CREATE TABLE IF NOT EXISTS entries (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE RESTRICT,
                 date TEXT NOT NULL,
                 is_income INTEGER NOT NULL CHECK (is_income IN (0, 1)),
                 category TEXT NOT NULL CHECK (length(category) > 0),
                 amount INTEGER NOT NULL CHECK (amount > 0)
             );
             CREATE INDEX IF NOT EXISTS entries_account ON entries(account_id);
             COMMIT;",
        )?;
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
            Change::AddAccount(name) => {
                let name = account_name(name)?;
                if tx.execute(
                    "INSERT INTO accounts (name) VALUES (?1) ON CONFLICT(name) DO NOTHING",
                    [name],
                )? == 0
                {
                    return Err("Счёт с таким именем уже существует.".into());
                }
            }
            Change::RenameAccount(id, name) => {
                let name = account_name(name)?;
                if tx.execute(
                    "UPDATE OR IGNORE accounts SET name = ?1 WHERE id = ?2",
                    params![name, id],
                )? == 0
                {
                    return Err("Счёт не найден или имя уже занято.".into());
                }
            }
            Change::ArchiveAccount(id, archived) => {
                if tx.execute(
                    "UPDATE accounts SET archived = ?1 WHERE id = ?2",
                    params![archived, id],
                )? == 0
                {
                    return Err("Счёт не найден.".into());
                }
            }
            Change::DeleteAccount(id) => {
                if tx.execute(
                    "DELETE FROM accounts WHERE id = ?1
                     AND NOT EXISTS (SELECT 1 FROM entries WHERE account_id = ?1)",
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
                let date = date.trim();
                if date.len() != 10
                    || date.starts_with("0000")
                    || !date.bytes().enumerate().all(|(index, byte)| match index {
                        4 | 7 => byte == b'-',
                        _ => byte.is_ascii_digit(),
                    })
                    || NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err()
                {
                    return Err("Укажите дату в формате ГГГГ-ММ-ДД.".into());
                }
                let amount = parse_amount(amount)
                    .ok_or("Введите положительную сумму, не более двух знаков после запятой.")?;
                if !kind.categories().contains(&category) {
                    return Err("Выберите категорию для этой операции.".into());
                }
                if tx.execute(
                    "INSERT INTO entries (account_id, date, is_income, category, amount)
                     SELECT id, ?2, ?3, ?4, ?5 FROM accounts WHERE id = ?1 AND archived = 0",
                    params![account_id, date, kind == Kind::Income, category, amount],
                )? == 0
                {
                    return Err("Выберите действующий счёт.".into());
                }
            }
            Change::DeleteEntry(id) => {
                if tx.execute("DELETE FROM entries WHERE id = ?1", [id])? == 0 {
                    return Err("Операция не найдена.".into());
                }
            }
        }
        let journal = Self::read_journal(&tx)?;
        tx.commit()?;
        Ok(journal)
    }

    fn read_journal(db: &Connection) -> Result<Journal> {
        let mut accounts = db.prepare("SELECT id, name, archived FROM accounts ORDER BY id")?;
        let accounts = accounts.query_map([], |row| {
            Ok(Account {
                id: row.get(0)?,
                name: row.get(1)?,
                archived: row.get(2)?,
                balance: 0,
                has_entries: false,
            })
        })?;
        let mut journal = Journal {
            accounts: accounts.collect::<rusqlite::Result<_>>()?,
            ..Journal::default()
        };
        let mut entries = db.prepare(
            "SELECT id, account_id, date, is_income, category, amount
             FROM entries ORDER BY date DESC, id DESC",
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
                journal.income += total;
                Kind::Income
            } else {
                account.balance -= total;
                journal.expense += total;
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

fn account_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Введите имя счёта.".into());
    }
    Ok(name)
}

fn parse_amount(text: &str) -> Option<i64> {
    let text = text.trim();
    let (whole, fraction) = text.split_once([',', '.']).unwrap_or((text, ""));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || (fraction.is_empty() && whole.len() != text.len())
    {
        return None;
    }
    let whole = whole.parse::<i64>().ok()?.checked_mul(100)?;
    let fraction = match fraction.as_bytes() {
        [] => 0,
        [a] => i64::from(a - b'0') * 10,
        [a, b] => i64::from(a - b'0') * 10 + i64::from(b - b'0'),
        _ => return None,
    };
    whole.checked_add(fraction).filter(|&amount| amount > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_accounts_and_entries_and_protects_their_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("keeper.sqlite3");
        let mut ledger = Ledger::open(&path)?;
        let journal = ledger.change(Change::AddAccount(" Карта "))?;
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

        let mut ledger = Ledger::open(&path)?;
        let journal = ledger.read()?;
        assert_eq!(&journal.accounts[0].name, "Основной");
        assert!(journal.accounts[0].archived);
        assert_eq!(
            (journal.income, journal.expense, journal.accounts[0].balance),
            (12_030, 2_015, 10_015)
        );
        assert_eq!(&journal.entries[0].category, "Продукты");
        let journal = ledger.change(Change::DeleteEntry(journal.entries[0].id))?;
        assert_eq!((journal.expense, journal.accounts[0].balance), (0, 12_030));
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
        let id = ledger.change(Change::AddAccount("Наличные"))?.accounts[0].id;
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
}
