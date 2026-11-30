mod accounts;
mod analysis;
mod entries;
mod export;
mod settings;
mod theme;

use self::analysis::Analysis;
use self::settings::Settings;
use crate::ledger::{Change, Currency, Journal, Kind, Ledger};
use anyhow::{Error, Result};
use chrono::Local;
use eframe::egui;
use std::path::PathBuf;

pub(crate) fn run(dir: PathBuf) -> Result<()> {
    let (settings, keeper) = Settings::load(dir)?;
    let app = App {
        show_settings: keeper.is_none(),
        keeper,
        settings,
    };
    eframe::run_native(
        "Keeper",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1080.0, 740.0])
                .with_min_inner_size([900.0, 630.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            theme::install(&creation.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| Error::msg(error.to_string()))
}

struct App {
    keeper: Option<Keeper>,
    settings: Settings,
    show_settings: bool,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let was_open = self.show_settings;
        if self.show_settings {
            self.show_settings = !self.settings.show(ctx, &mut self.keeper);
        } else if let Some(keeper) = &mut self.keeper {
            self.show_settings = keeper.show(ctx);
        }
        if self.show_settings != was_open {
            ctx.request_repaint();
        }
    }
}

struct Keeper {
    ledger: Ledger,
    journal: Journal,
    analysis: Analysis,
    account_name: String,
    account_currency: Currency,
    account_opening_balance: String,
    editing_account: Option<i64>,
    entry_account: Option<i64>,
    entry_kind: Kind,
    entry_date: String,
    entry_time: String,
    entry_amount: String,
    entry_category: Option<i64>,
    category_name: Option<String>,
    removal: Option<Removal>,
    error: Option<String>,
}

#[derive(Clone, Copy)]
enum Removal {
    Account(i64),
    Entry(i64),
}

impl Keeper {
    fn new(ledger: Ledger, journal: Journal) -> Self {
        let entry_account = first_active_account(&journal);
        let now = Local::now();
        Self {
            ledger,
            journal,
            analysis: Analysis::default(),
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

    fn show(&mut self, ctx: &egui::Context) -> bool {
        egui::SidePanel::left("accounts")
            .exact_width(255.0)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(theme::SIDEBAR)
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                self.accounts(ui);
            });
        if self.category_name.is_none()
            && let Some(error) = &self.error
        {
            egui::TopBottomPanel::bottom("error").show(ctx, |ui| {
                ui.colored_label(ui.visuals().error_fg_color, error);
            });
        }
        let open_settings = egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(18))
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Личные финансы").small().color(theme::INCOME));
                let open_settings = ui
                    .horizontal(|ui| {
                        ui.heading(egui::RichText::new("Журнал").size(29.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.button("Настройки").clicked()
                        })
                        .inner
                    })
                    .inner;
                ui.add_space(7.0);
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::WHITE)
                    .stroke(egui::Stroke::new(1.0, theme::LINE))
                    .corner_radius(8)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        self.entry_form(ui);
                    });
                ui.add_space(10.0);
                self.analysis.show(ui, &self.journal);
                ui.add_space(6.0);
                ui.separator();
                self.entries(ui);
                open_settings
            })
            .inner;
        self.confirm_removal(ctx);
        self.category_form(ctx);
        open_settings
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
