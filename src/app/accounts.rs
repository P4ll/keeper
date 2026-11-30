use super::{Keeper, Removal, format_amount};
use crate::ledger::{Change, Currency};
use eframe::egui;

impl Keeper {
    pub(super) fn accounts(&mut self, ui: &mut egui::Ui) {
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
                            ui.weak(account.currency.code());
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
                None => Change::AddAccount(&self.account_name, self.account_currency),
            };
            let result = self.ledger.change(change);
            if self.accept(result) {
                self.editing_account = None;
                self.account_name.clear();
                self.account_currency = Currency::default();
            }
        } else if cancel {
            self.editing_account = None;
            self.account_name.clear();
            self.error = None;
        }
    }
}
