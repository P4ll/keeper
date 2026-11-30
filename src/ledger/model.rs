use chrono::NaiveDate;
use std::error::Error;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Currency {
    #[default]
    Rur,
    Usd,
    Eur,
}

impl Currency {
    pub const ALL: [Self; 3] = [Self::Rur, Self::Usd, Self::Eur];

    pub fn code(self) -> &'static str {
        match self {
            Self::Rur => "RUR",
            Self::Usd => "USD",
            Self::Eur => "EUR",
        }
    }
}

pub struct Account {
    pub id: i64,
    pub name: String,
    pub currency: Currency,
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
pub struct Totals {
    pub income: i128,
    pub expense: i128,
}

#[derive(Default)]
pub struct Journal {
    pub accounts: Vec<Account>,
    pub entries: Vec<Entry>,
    totals: [Option<Totals>; Currency::ALL.len()],
}

impl Journal {
    pub fn totals(&self, currency: Currency) -> Option<&Totals> {
        self.totals[currency as usize].as_ref()
    }

    pub(super) fn totals_mut(&mut self, currency: Currency) -> &mut Totals {
        self.totals[currency as usize].get_or_insert_with(Totals::default)
    }
}

pub enum Change<'a> {
    AddAccount(&'a str, Currency),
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

pub(super) fn validate_entry<'a>(
    kind: Kind,
    date: &'a str,
    amount: &str,
    category: &str,
) -> Result<(&'a str, i64)> {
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
    Ok((date, amount))
}

pub(super) fn account_name(name: &str) -> Result<&str> {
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
