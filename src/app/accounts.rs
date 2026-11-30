use super::{Keeper, Removal, format_amount};
use crate::ledger::{Change, Currency};

#[derive(Clone, Debug)]
pub(crate) enum AccountAction {
    Name(String),
    OpeningBalance(String),
    Currency(Currency),
    Edit(i64),
    Archive(i64, bool),
    Remove(i64),
    Save,
    Cancel,
}

impl Keeper {
    pub(crate) fn update_account(&mut self, message: AccountAction) {
        match message {
            AccountAction::Name(value) => self.account_name = value,
            AccountAction::OpeningBalance(value) => self.account_opening_balance = value,
            AccountAction::Currency(value) => self.account_currency = value,
            AccountAction::Edit(id) => {
                if let Some(account) = self
                    .journal
                    .accounts
                    .iter()
                    .find(|account| account.id == id)
                {
                    self.editing_account = Some(id);
                    self.account_name.clone_from(&account.name);
                    self.account_currency = account.currency;
                    self.account_opening_balance =
                        format_amount(i128::from(account.opening_balance));
                    self.error = None;
                }
            }
            AccountAction::Archive(id, archived) => {
                let result = self.ledger.change(Change::ArchiveAccount(id, archived));
                self.accept(result);
            }
            AccountAction::Remove(id) => self.removal = Some(Removal::Account(id)),
            AccountAction::Save => {
                let change = match self.editing_account {
                    Some(id) => {
                        Change::EditAccount(id, &self.account_name, &self.account_opening_balance)
                    }
                    None => Change::AddAccount(
                        &self.account_name,
                        self.account_currency,
                        &self.account_opening_balance,
                    ),
                };
                let result = self.ledger.change(change);
                if self.accept(result) {
                    self.clear_account_form();
                }
            }
            AccountAction::Cancel => {
                self.clear_account_form();
                self.error = None;
            }
        }
    }

    pub(super) fn clear_account_form(&mut self) {
        self.editing_account = None;
        self.account_name.clear();
        self.account_currency = Currency::default();
        self.account_opening_balance.clear();
    }
}
