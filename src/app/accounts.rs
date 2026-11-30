use super::{Keeper, Removal, format_amount, theme};
use crate::ledger::{Change, Currency};
use eframe::egui;

impl Keeper {
    pub(super) fn accounts(&mut self, ui: &mut egui::Ui) {
        ui.heading(egui::RichText::new("Счета").size(21.0));
        ui.add_space(7.0);
        if self.journal.accounts.is_empty() {
            ui.weak("Создайте счёт, чтобы начать учёт.");
        }
        let mut change = None;
        egui::ScrollArea::vertical()
            .id_salt("accounts-scroll")
            .max_height((ui.available_height() - 200.0).max(80.0))
            .show(ui, |ui| {
                for account in &self.journal.accounts {
                    ui.push_id(account.id, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&account.name).strong())
                                .truncate(),
                        );
                        ui.horizontal(|ui| {
                            let amount = egui::RichText::new(format_amount(account.balance))
                                .monospace()
                                .size(17.0);
                            ui.label(amount);
                            ui.weak(account.currency.code());
                            if account.archived {
                                ui.weak("В архиве");
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.small_button("Редактировать").clicked() {
                                self.editing_account = Some(account.id);
                                self.account_name.clone_from(&account.name);
                                self.account_currency = account.currency;
                                self.account_opening_balance =
                                    format_amount(i128::from(account.opening_balance));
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
                        ui.add_space(4.0);
                    });
                }
            });
        if let Some(change) = change {
            let result = self.ledger.change(change);
            self.accept(result);
        }
        ui.add_space(12.0);
        ui.heading(if self.editing_account.is_some() {
            "Редактировать счёт"
        } else {
            "Новый счёт"
        });
        let label = ui.label("Название");
        ui.add(egui::TextEdit::singleline(&mut self.account_name).desired_width(f32::INFINITY))
            .labelled_by(label.id);
        if self.editing_account.is_none() {
            ui.horizontal(|ui| {
                let label = ui.label("Валюта");
                egui::ComboBox::from_id_salt("new-account-currency")
                    .selected_text(self.account_currency.code())
                    .show_ui(ui, |ui| {
                        for currency in Currency::ALL {
                            if ui
                                .selectable_value(
                                    &mut self.account_currency,
                                    currency,
                                    currency.code(),
                                )
                                .clicked()
                            {
                                ui.close();
                            }
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
        }
        let label = ui
            .horizontal(|ui| {
                let label = ui.label("Начальный остаток");
                ui.weak(self.account_currency.code());
                label
            })
            .inner;
        ui.add(
            egui::TextEdit::singleline(&mut self.account_opening_balance)
                .desired_width(f32::INFINITY)
                .hint_text("0,00"),
        )
        .labelled_by(label.id);
        let (save, cancel) = ui
            .horizontal(|ui| {
                if self.editing_account.is_some() {
                    (
                        theme::primary(ui, "Сохранить").clicked(),
                        ui.button("Отмена").clicked(),
                    )
                } else {
                    (theme::primary(ui, "Создать счёт").clicked(), false)
                }
            })
            .inner;
        if save {
            let change = match self.editing_account {
                Some(id) => Change::EditAccount(id, &self.account_name, &self.account_opening_balance),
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
        } else if cancel {
            self.clear_account_form();
            self.error = None;
        }
    }

    pub(super) fn clear_account_form(&mut self) {
        self.editing_account = None;
        self.account_name.clear();
        self.account_currency = Currency::default();
        self.account_opening_balance.clear();
    }
}
