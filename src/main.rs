mod ledger;

use chrono::Local;
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use ledger::{Change, Journal, Kind, Ledger};
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt, path::PathBuf};

fn main() -> ledger::Result<()> {
    let home = std::env::var_os("HOME").ok_or("Не задана домашняя папка (HOME).")?;
    let dir = PathBuf::from(home).join("Library/Application Support/Keeper");
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let app = Keeper::open(Ledger::open(&dir.join("keeper.sqlite3"))?)?;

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

    fn accounts(&mut self, ui: &mut egui::Ui) {
        ui.heading("Счета");
        ui.add_space(8.0);
        let mut change = None;
        egui::ScrollArea::vertical()
            .id_salt("accounts-scroll")
            .max_height((ui.available_height() - 120.0).max(80.0))
            .show(ui, |ui| {
                for account in &self.journal.accounts {
                    ui.push_id(account.id, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&account.name).strong())
                                .truncate(),
                        );
                        ui.horizontal(|ui| {
                            ui.monospace(format_amount(account.balance));
                            if account.archived {
                                ui.weak("В архиве");
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.small_button("Переименовать").clicked() {
                                self.editing_account = Some(account.id);
                                self.account_name.clone_from(&account.name);
                                self.error = None;
                            }
                            if account.archived {
                                if ui.small_button("Вернуть").clicked() {
                                    change = Some(Change::ArchiveAccount(account.id, false));
                                }
                            } else if account.has_entries && ui.small_button("В архив").clicked()
                            {
                                change = Some(Change::ArchiveAccount(account.id, true));
                            }
                            if !account.has_entries && ui.small_button("Удалить").clicked() {
                                self.removal = Some(Removal::Account(account.id));
                            }
                        });
                        ui.separator();
                    });
                }
            });
        if let Some(change) = change {
            let result = self.ledger.change(change);
            self.accept(result);
        }
        ui.add_space(10.0);
        let label = ui.label(if self.editing_account.is_some() {
            "Новое имя счёта"
        } else {
            "Имя нового счёта"
        });
        ui.add(egui::TextEdit::singleline(&mut self.account_name).desired_width(f32::INFINITY))
            .labelled_by(label.id);
        let (save, cancel) = ui
            .horizontal(|ui| {
                if self.editing_account.is_some() {
                    (
                        ui.button("Сохранить имя").clicked(),
                        ui.button("Отмена").clicked(),
                    )
                } else {
                    (ui.button("Создать счёт").clicked(), false)
                }
            })
            .inner;
        if save {
            let change = match self.editing_account {
                Some(id) => Change::RenameAccount(id, &self.account_name),
                None => Change::AddAccount(&self.account_name),
            };
            let result = self.ledger.change(change);
            if self.accept(result) {
                self.editing_account = None;
                self.account_name.clear();
            }
        } else if cancel {
            self.editing_account = None;
            self.account_name.clear();
            self.error = None;
        }
    }

    fn entry_form(&mut self, ui: &mut egui::Ui) {
        ui.heading("Новая операция");
        if self.entry_account.is_none() {
            ui.weak("Создайте или верните из архива счёт, чтобы добавить операцию.");
            return;
        }
        let previous_kind = self.entry_kind;
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.entry_kind, Kind::Expense, Kind::Expense.label());
            ui.radio_value(&mut self.entry_kind, Kind::Income, Kind::Income.label());
        });
        if previous_kind != self.entry_kind {
            self.entry_category = None;
        }

        ui.columns(2, |cols| {
            let label = cols[0].label("Счёт");
            let selected = self
                .journal
                .accounts
                .iter()
                .find(|account| Some(account.id) == self.entry_account)
                .map_or("Выберите счёт", |account| account.name.as_str());
            egui::ComboBox::from_id_salt("entry-account")
                .width(cols[0].available_width())
                .truncate()
                .selected_text(selected)
                .show_ui(&mut cols[0], |ui| {
                    for account in &self.journal.accounts {
                        if !account.archived
                            && ui
                                .selectable_value(
                                    &mut self.entry_account,
                                    Some(account.id),
                                    &account.name,
                                )
                                .clicked()
                        {
                            ui.close();
                        }
                    }
                })
                .response
                .labelled_by(label.id);
            let label = cols[1].label("Категория");
            egui::ComboBox::from_id_salt("entry-category")
                .width(cols[1].available_width())
                .selected_text(self.entry_category.unwrap_or("Выберите категорию"))
                .show_ui(&mut cols[1], |ui| {
                    for &category in self.entry_kind.categories() {
                        if ui
                            .selectable_value(&mut self.entry_category, Some(category), category)
                            .clicked()
                        {
                            ui.close();
                        }
                    }
                })
                .response
                .labelled_by(label.id);
        });
        ui.columns(2, |cols| {
            let label = cols[0].label("Дата (ГГГГ-ММ-ДД)");
            cols[0]
                .add(egui::TextEdit::singleline(&mut self.entry_date).desired_width(f32::INFINITY))
                .labelled_by(label.id);
            let label = cols[1].label("Сумма");
            cols[1]
                .add(
                    egui::TextEdit::singleline(&mut self.entry_amount)
                        .desired_width(f32::INFINITY)
                        .hint_text("0,00"),
                )
                .labelled_by(label.id);
        });
        if ui.button("Добавить операцию").clicked()
            && let Some(account_id) = self.entry_account
        {
            let result = self.ledger.change(Change::AddEntry {
                account_id,
                kind: self.entry_kind,
                date: &self.entry_date,
                amount: &self.entry_amount,
                category: self.entry_category.unwrap_or_default(),
            });
            if self.accept(result) {
                self.entry_amount.clear();
            }
        }
    }

    fn entries(&mut self, ui: &mut egui::Ui) {
        ui.heading("Операции");
        if self.journal.entries.is_empty() {
            ui.weak("Здесь появятся добавленные доходы и расходы.");
            return;
        }
        TableBuilder::new(ui)
            .striped(true)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::exact(104.0))
            .column(Column::remainder().at_least(115.0).clip(true))
            .column(Column::remainder().at_least(105.0).clip(true))
            .column(Column::exact(115.0).clip(true))
            .column(Column::exact(72.0))
            .header(24.0, |mut header| {
                for title in ["Дата", "Счёт", "Категория", "Сумма", ""] {
                    header.col(|ui| {
                        ui.strong(title);
                    });
                }
            })
            .body(|body| {
                body.rows(30.0, self.journal.entries.len(), |mut row| {
                    let entry = &self.journal.entries[row.index()];
                    row.col(|ui| {
                        ui.label(&entry.date);
                    });
                    row.col(|ui| {
                        ui.add(
                            egui::Label::new(&self.journal.accounts[entry.account].name).truncate(),
                        );
                    });
                    row.col(|ui| {
                        ui.label(&entry.category);
                    });
                    row.col(|ui| {
                        let sign = if entry.kind == Kind::Expense {
                            '−'
                        } else {
                            '+'
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{sign}{}",
                                    format_amount(i128::from(entry.amount))
                                ))
                                .monospace(),
                            )
                            .truncate(),
                        );
                    });
                    row.col(|ui| {
                        if ui.small_button("Удалить").clicked() {
                            self.removal = Some(Removal::Entry(entry.id));
                        }
                    });
                });
            });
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
            ui.columns(3, |cols| {
                for (col, (label, amount)) in cols.iter_mut().zip([
                    ("Остаток", self.journal.income - self.journal.expense),
                    ("Доходы", self.journal.income),
                    ("Расходы", self.journal.expense),
                ]) {
                    col.label(label);
                    col.label(
                        egui::RichText::new(format_amount(amount))
                            .monospace()
                            .strong()
                            .size(20.0),
                    );
                }
            });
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
