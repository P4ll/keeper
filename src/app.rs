mod accounts;
mod entries;

use crate::ledger::{self, Change, Currency, Journal, Kind, Ledger};
use chrono::Local;
use eframe::egui;

pub(crate) fn run(ledger: Ledger) -> ledger::Result<()> {
    let app = Keeper::open(ledger)?;
    eframe::run_native(
        "Keeper",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1080.0, 740.0])
                .with_min_inner_size([900.0, 630.0]),
            ..Default::default()
        },
        Box::new(|_| Ok(Box::new(app))),
    )?;
    Ok(())
}

struct Keeper {
    ledger: Ledger,
    journal: Journal,
    account_name: String,
    account_currency: Currency,
    editing_account: Option<i64>,
    entry_account: Option<i64>,
    entry_kind: Kind,
    entry_date: String,
    entry_amount: String,
    entry_category: Option<&'static str>,
    removal: Option<Removal>,
    error: Option<String>,
}

#[derive(Clone, Copy)]
enum Removal {
    Account(i64),
    Entry(i64),
}

impl Keeper {
    fn open(mut ledger: Ledger) -> ledger::Result<Self> {
        let journal = ledger.read()?;
        let entry_account = first_active_account(&journal);
        Ok(Self {
            ledger,
            journal,
            account_name: String::new(),
            account_currency: Currency::default(),
            editing_account: None,
            entry_account,
            entry_kind: Kind::Expense,
            entry_date: Local::now().format("%Y-%m-%d").to_string(),
            entry_amount: String::new(),
            entry_category: None,
            removal: None,
            error: None,
        })
    }

    fn accept(&mut self, result: ledger::Result<Journal>) -> bool {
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
                    self.editing_account = None;
                    self.account_name.clear();
                }
                self.journal = journal;
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }

    fn confirm_removal(&mut self, ctx: &egui::Context) {
        let Some(removal) = self.removal else { return };
        let modal = egui::Modal::new(egui::Id::new("remove")).show(ctx, |ui| {
            ui.heading(match removal {
                Removal::Account(_) => "Удалить счёт?",
                Removal::Entry(_) => "Удалить операцию?",
            });
            ui.label("Это действие нельзя отменить.");
            ui.horizontal(|ui| {
                (
                    ui.button("Отмена").clicked(),
                    ui.button("Удалить").clicked(),
                )
            })
            .inner
        });
        let (cancel, confirm) = modal.inner;
        if confirm {
            let change = match removal {
                Removal::Account(id) => Change::DeleteAccount(id),
                Removal::Entry(id) => Change::DeleteEntry(id),
            };
            let result = self.ledger.change(change);
            self.accept(result);
            self.removal = None;
        } else if cancel || modal.should_close() {
            self.removal = None;
        }
    }
}

impl eframe::App for Keeper {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::SidePanel::left("accounts")
            .exact_width(255.0)
            .show(ctx, |ui| {
                self.accounts(ui);
            });
        if let Some(error) = &self.error {
            egui::TopBottomPanel::bottom("error").show(ctx, |ui| {
                ui.colored_label(ui.visuals().error_fg_color, error);
            });
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Журнал");
            ui.weak("Итоги за всё время");
            ui.add_space(6.0);
            if self.journal.accounts.is_empty() {
                ui.weak("Пока нет счетов.");
            } else {
                egui::Grid::new("currency-totals")
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        for label in ["Валюта", "Остаток", "Доходы", "Расходы"] {
                            ui.strong(label);
                        }
                        ui.end_row();
                        for currency in Currency::ALL {
                            if let Some(totals) = self.journal.totals(currency) {
                                ui.strong(currency.code());
                                ui.monospace(format_amount(totals.income - totals.expense));
                                ui.monospace(format_amount(totals.income));
                                ui.monospace(format_amount(totals.expense));
                                ui.end_row();
                            }
                        }
                    });
            }
            ui.add_space(10.0);
            ui.separator();
            self.entry_form(ui);
            ui.add_space(10.0);
            ui.separator();
            self.entries(ui);
        });
        self.confirm_removal(ctx);
    }
}

fn first_active_account(journal: &Journal) -> Option<i64> {
    journal
        .accounts
        .iter()
        .find(|account| !account.archived)
        .map(|account| account.id)
}

fn format_amount(amount: i128) -> String {
    let sign = if amount < 0 { "−" } else { "" };
    let amount = amount.unsigned_abs();
    format!("{sign}{},{:02}", amount / 100, amount % 100)
}
