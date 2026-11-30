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
    pub opening_balance: i64,
    pub balance: i128,
    pub has_entries: bool,
}

impl Account {
    pub(super) fn new(
        id: i64,
        name: String,
        currency: Currency,
        archived: bool,
        opening_balance: i64,
    ) -> Self {
        Self {
            id,
            name,
            currency,
            archived,
            opening_balance,
            balance: i128::from(opening_balance),
            has_entries: false,
        }
    }
}

pub struct Entry {
    pub id: i64,
    pub account: usize,
    pub date: String,
    pub time: Option<String>,
    pub kind: Kind,
    pub category: String,
    pub amount: i64,
}

impl Entry {
    pub(crate) fn signed_amount(&self) -> i128 {
        let amount = i128::from(self.amount);
        match self.kind {
            Kind::Income => amount,
            Kind::Expense => -amount,
        }
    }
}

#[derive(Default)]
pub struct Journal {
    pub accounts: Vec<Account>,
    pub entries: Vec<Entry>,
}

impl Journal {
    pub(super) fn record(&mut self, entry: Entry) {
        let account = &mut self.accounts[entry.account];
        account.balance += entry.signed_amount();
        account.has_entries = true;
        self.entries.push(entry);
    }
}

pub enum Change<'a> {
    AddAccount(&'a str, Currency, &'a str),
    EditAccount(i64, &'a str, &'a str),
    ArchiveAccount(i64, bool),
    DeleteAccount(i64),
    AddEntry {
        account_id: i64,
        kind: Kind,
        date: &'a str,
        time: &'a str,
        amount: &'a str,
        category: &'a str,
    },
    DeleteEntry(i64),
}

pub(super) fn validate_entry<'a>(
    kind: Kind,
    date: &'a str,
    time: &'a str,
    amount: &str,
    category: &str,
) -> Result<(&'a str, &'a str, i64)> {
    let date = date.trim();
    if parse_date(date).is_none() {
        return Err("Укажите дату в формате ГГГГ-ММ-ДД.".into());
    }
    let time = time.trim();
    if !matches!(
        time.as_bytes(),
        [b'0'..=b'2', b'0'..=b'9', b':', b'0'..=b'5', b'0'..=b'9']
    ) || time >= "24:00"
    {
        return Err("Укажите время в формате ЧЧ:ММ (от 00:00 до 23:59).".into());
    }
    let amount = parse_amount(amount.trim())
        .filter(|&amount| amount > 0)
        .ok_or("Введите положительную сумму, не более двух знаков после запятой.")?;
    if !kind.categories().contains(&category) {
        return Err("Выберите категорию для этой операции.".into());
    }
    Ok((date, time, amount))
}

pub(super) fn parse_date(date: &str) -> Option<NaiveDate> {
    if date.len() != 10
        || date.starts_with("0000")
        || !date.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
    {
        return None;
    }
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

pub(super) fn account_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Введите имя счёта.".into());
    }
    Ok(name)
}

pub(super) fn opening_balance(text: &str) -> Result<i64> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(0);
    }
    parse_amount(text).ok_or(
        "Введите начальный остаток числом, не более двух знаков после запятой.".into(),
    )
}

fn parse_amount(text: &str) -> Option<i64> {
    let (sign, text) = text
        .strip_prefix(['-', '−'])
        .map_or((1, text), |digits| (-1, digits));
    let (whole, fraction) = text.split_once([',', '.']).unwrap_or((text, ""));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || (fraction.is_empty() && whole.len() != text.len())
    {
        return None;
    }
    let whole = whole.parse::<i64>().ok()?.checked_mul(100 * sign)?;
    let fraction = match fraction.as_bytes() {
        [] => 0,
        [a] => i64::from(a - b'0') * 10,
        [a, b] => i64::from(a - b'0') * 10 + i64::from(b - b'0'),
        _ => return None,
    };
    whole.checked_add(fraction * sign)
}
