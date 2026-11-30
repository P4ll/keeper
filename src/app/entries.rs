use super::{Keeper, Removal};
use crate::ledger::{Change, Kind};
use chrono::Local;

#[derive(Clone)]
pub(crate) enum EntryAction {
    Kind(Kind),
    Account(i64),
    Category(i64),
    Date(String),
    Time(String),
    Amount(String),
    Add,
    OpenCategory,
    CategoryName(String),
    AddCategory,
    DismissCategory,
    Remove(i64),
}

impl Keeper {
    pub(crate) fn update_entry(&mut self, message: EntryAction) {
        match message {
            EntryAction::Kind(kind) => {
                if self.entry_kind != kind {
                    self.entry_kind = kind;
                    self.entry_category = None;
                }
            }
            EntryAction::Account(id) => self.entry_account = Some(id),
            EntryAction::Category(id) => self.entry_category = Some(id),
            EntryAction::Date(value) => self.entry_date = value,
            EntryAction::Time(value) => self.entry_time = value,
            EntryAction::Amount(value) => self.entry_amount = value,
            EntryAction::Add => {
                let Some(account_id) = self.entry_account else {
                    return;
                };
                let category = self
                    .entry_category
                    .and_then(|id| self.journal.category_index(id))
                    .map_or("", |index| self.journal.categories[index].name.as_str());
                let result = self.ledger.change(Change::AddEntry {
                    account_id,
                    kind: self.entry_kind,
                    date: &self.entry_date,
                    time: &self.entry_time,
                    amount: &self.entry_amount,
                    category,
                });
                if self.accept(result) {
                    self.entry_amount.clear();
                    self.entry_time = Local::now().format("%H:%M").to_string();
                }
            }
            EntryAction::OpenCategory => {
                self.category_name = Some(String::new());
                self.error = None;
            }
            EntryAction::CategoryName(value) => {
                if let Some(name) = &mut self.category_name {
                    *name = value;
                }
            }
            EntryAction::AddCategory => {
                let Some(name) = &self.category_name else {
                    return;
                };
                let kind = self.entry_kind;
                let result = self.ledger.change(Change::AddCategory(kind, name));
                let id = result.as_ref().ok().and_then(|journal| {
                    let name = name.trim();
                    journal
                        .categories
                        .iter()
                        .find(|item| item.kind == kind && item.name == name)
                        .map(|item| item.id)
                });
                if self.accept(result) {
                    self.entry_category = id;
                    self.category_name = None;
                }
            }
            EntryAction::DismissCategory => {
                self.category_name = None;
                self.error = None;
            }
            EntryAction::Remove(id) => self.removal = Some(Removal::Entry(id)),
        }
    }
}
