pub(crate) mod accounts;
pub(crate) mod analysis;
pub(crate) mod entries;
pub(crate) mod export;
pub(crate) mod settings;

use self::analysis::Analysis;
use crate::ledger::{Change, Currency, Journal, Kind, Ledger};
use anyhow::Result;
use chrono::Local;

pub(crate) struct Keeper {
    ledger: Ledger,
    pub(crate) journal: Journal,
    pub(crate) analysis: Analysis,
    pub(crate) account_name: String,
    pub(crate) account_currency: Currency,
    pub(crate) account_opening_balance: String,
    pub(crate) editing_account: Option<i64>,
    pub(crate) entry_account: Option<i64>,
    pub(crate) entry_kind: Kind,
    pub(crate) entry_date: String,
    pub(crate) entry_time: String,
    pub(crate) entry_amount: String,
    pub(crate) entry_category: Option<i64>,
    pub(crate) category_name: Option<String>,
    pub(crate) removal: Option<Removal>,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum Removal {
    Account(i64),
    Entry(i64),
}

impl Keeper {
    fn new(ledger: Ledger, journal: Journal) -> Self {
        let entry_account = first_active_account(&journal);
        let now = Local::now();
        let mut analysis = Analysis::default();
        analysis.refresh(&journal);
        Self {
            ledger,
            journal,
            analysis,
            account_name: String::new(),
            account_currency: Currency::default(),
            account_opening_balance: String::new(),
            editing_account: None,
            entry_account,
            entry_kind: Kind::Expense,
            entry_date: now.format("%Y-%m-%d").to_string(),
            entry_time: now.format("%H:%M").to_string(),
            entry_amount: String::new(),
            entry_category: None,
            category_name: None,
            removal: None,
            error: None,
        }
    }

    fn accept(&mut self, result: Result<Journal>) -> bool {
        match result {
            Ok(journal) => {
                if !journal
                    .accounts
                    .iter()
                    .any(|account| !account.archived && Some(account.id) == self.entry_account)
                {
                    self.entry_account = first_active_account(&journal);
                }
                if self
                    .editing_account
                    .is_some_and(|id| !journal.accounts.iter().any(|account| account.id == id))
                {
                    self.clear_account_form();
                }
                self.journal = journal;
                self.analysis.invalidate();
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }

    pub(crate) fn confirm_removal(&mut self) {
        let change = match self.removal.take() {
            Some(Removal::Account(id)) => Change::DeleteAccount(id),
            Some(Removal::Entry(id)) => Change::DeleteEntry(id),
            None => return,
        };
        let result = self.ledger.change(change);
        self.accept(result);
    }

    pub(crate) fn cancel_removal(&mut self) -> bool {
        self.removal.take().is_some()
    }
}

fn first_active_account(journal: &Journal) -> Option<i64> {
    journal
        .accounts
        .iter()
        .find(|account| !account.archived)
        .map(|account| account.id)
}

pub(crate) fn format_amount(amount: i128) -> String {
    let sign = if amount < 0 { "−" } else { "" };
    let amount = amount.unsigned_abs();
    format!("{sign}{},{:02}", amount / 100, amount % 100)
}
