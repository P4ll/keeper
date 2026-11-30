use super::model::{Currency, Journal, Kind, parse_date};
use chrono::{Days, Months, NaiveDate};
use std::collections::HashSet;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Period {
    #[default]
    All,
    Week,
    Month,
    Quarter,
    Year,
    Custom,
}

impl Period {
    pub(crate) const ALL: [Self; 6] = [
        Self::All,
        Self::Week,
        Self::Month,
        Self::Quarter,
        Self::Year,
        Self::Custom,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "За всё время",
            Self::Week => "За последнюю неделю",
            Self::Month => "За последний месяц",
            Self::Quarter => "За последние 3 месяца",
            Self::Year => "За последний год",
            Self::Custom => "Свой диапазон",
        }
    }
}

#[derive(Default)]
pub(crate) struct Filters {
    pub(crate) period: Period,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) kind: Option<Kind>,
    hidden: [HashSet<&'static str>; 2],
}

impl Filters {
    pub(crate) fn shows_kind(&self, kind: Kind) -> bool {
        self.kind.is_none_or(|selected| selected == kind)
    }

    pub(crate) fn hidden_categories(&mut self, kind: Kind) -> &mut HashSet<&'static str> {
        &mut self.hidden[kind as usize]
    }

    fn bounds(&self, today: NaiveDate) -> Result<Option<(NaiveDate, NaiveDate)>, &'static str> {
        let from = match self.period {
            Period::All => return Ok(None),
            Period::Custom => {
                let from =
                    parse_date(self.from.trim()).ok_or("Укажите начальную дату: ГГГГ-ММ-ДД.")?;
                let to = parse_date(self.to.trim()).ok_or("Укажите конечную дату: ГГГГ-ММ-ДД.")?;
                if from > to {
                    return Err("Начальная дата не может быть позже конечной.");
                }
                return Ok(Some((from, to)));
            }
            Period::Week => today.checked_sub_days(Days::new(6)),
            Period::Month => today.checked_sub_months(Months::new(1)),
            Period::Quarter => today.checked_sub_months(Months::new(3)),
            Period::Year => today.checked_sub_months(Months::new(12)),
        };
        Ok(Some((from.unwrap_or(NaiveDate::MIN), today)))
    }
}

#[derive(Default)]
pub(crate) struct Totals {
    pub(crate) income: i128,
    pub(crate) expense: i128,
}

#[derive(Default)]
pub(crate) struct Report {
    pub(crate) rows: Vec<usize>,
    pub(crate) error: Option<&'static str>,
    totals: [Option<Totals>; Currency::ALL.len()],
}

impl Report {
    pub(crate) fn rebuild(&mut self, journal: &Journal, filters: &Filters, today: NaiveDate) {
        self.rows.clear();
        self.totals = Default::default();
        self.error = None;
        let bounds = match filters.bounds(today) {
            Ok(bounds) => bounds.map(|(from, to)| (from.to_string(), to.to_string())),
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        // Journal dates are ISO strings ordered newest first.
        let entries = &journal.entries;
        let (start, end) = match bounds {
            Some((from, to)) => (
                entries.partition_point(|entry| entry.date > to),
                entries.partition_point(|entry| entry.date >= from),
            ),
            None => (0, entries.len()),
        };
        for (index, entry) in entries.iter().enumerate().take(end).skip(start) {
            if !filters.shows_kind(entry.kind)
                || filters.hidden[entry.kind as usize].contains(entry.category.as_str())
            {
                continue;
            }
            self.rows.push(index);
            let currency = journal.accounts[entry.account].currency;
            let totals = self.totals[currency as usize].get_or_insert_with(Totals::default);
            match entry.kind {
                Kind::Income => totals.income += i128::from(entry.amount),
                Kind::Expense => totals.expense += i128::from(entry.amount),
            }
        }
    }

    pub(crate) fn totals(&self, currency: Currency) -> Option<&Totals> {
        self.totals[currency as usize].as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_end_today_and_clamp_calendar_months_and_years() {
        let today = parse_date("2024-05-31").unwrap();
        for (period, expected) in [
            (Period::Week, "2024-05-25"),
            (Period::Month, "2024-04-30"),
            (Period::Quarter, "2024-02-29"),
            (Period::Year, "2023-05-31"),
        ] {
            let filters = Filters {
                period,
                ..Filters::default()
            };
            assert_eq!(
                filters.bounds(today),
                Ok(Some((parse_date(expected).unwrap(), today)))
            );
        }
        let leap_day = parse_date("2024-02-29").unwrap();
        let filters = Filters {
            period: Period::Year,
            ..Filters::default()
        };
        assert_eq!(
            filters.bounds(leap_day),
            Ok(Some((parse_date("2023-02-28").unwrap(), leap_day)))
        );
    }

    #[test]
    fn rejects_invalid_and_reversed_dates() {
        let mut filters = Filters {
            period: Period::Custom,
            from: "2026-02-29".into(),
            to: "2026-02-01".into(),
            ..Filters::default()
        };
        assert!(filters.bounds(NaiveDate::MIN).is_err());
        filters.from = "2026-02-28".into();
        assert!(filters.bounds(NaiveDate::MIN).is_err());
        filters.to = "2026-02-28".into();
        let day = parse_date("2026-02-28").unwrap();
        assert_eq!(filters.bounds(NaiveDate::MIN), Ok(Some((day, day))));
    }
}
