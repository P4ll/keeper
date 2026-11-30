use super::{Keeper, Removal, format_amount};
use crate::ledger::{Change, Kind};
use eframe::egui;
use egui_extras::{Column, TableBuilder};

impl Keeper {
    pub(super) fn entry_form(&mut self, ui: &mut egui::Ui) {
        ui.heading("Новая операция");
        let Some(mut account) = self
            .journal
            .accounts
            .iter()
            .find(|account| Some(account.id) == self.entry_account)
        else {
            ui.weak("Создайте или верните из архива счёт, чтобы добавить операцию.");
            return;
        };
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
            egui::ComboBox::from_id_salt("entry-account")
                .width(cols[0].available_width())
                .truncate()
                .selected_text(&account.name)
                .show_ui(&mut cols[0], |ui| {
                    for candidate in &self.journal.accounts {
                        if !candidate.archived
                            && ui
                                .selectable_value(
                                    &mut self.entry_account,
                                    Some(candidate.id),
                                    &candidate.name,
                                )
                                .clicked()
                        {
                            account = candidate;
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
            let label = cols[1]
                .horizontal(|ui| {
                    let label = ui.label("Сумма");
                    ui.weak(account.currency.code());
                    label
                })
                .inner;
            cols[1]
                .add(
                    egui::TextEdit::singleline(&mut self.entry_amount)
                        .desired_width(f32::INFINITY)
                        .hint_text("0,00"),
                )
                .labelled_by(label.id);
        });
        if ui.button("Добавить операцию").clicked() {
            let result = self.ledger.change(Change::AddEntry {
                account_id: account.id,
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

    pub(super) fn entries(&mut self, ui: &mut egui::Ui) {
        ui.heading("Операции");
        if self.analysis.report.error.is_some() {
            return;
        }
        if self.journal.entries.is_empty() {
            ui.weak("Здесь появятся добавленные доходы и расходы.");
            return;
        }
        let rows = &self.analysis.report.rows;
        if rows.is_empty() {
            ui.weak("Нет операций по выбранным фильтрам.");
            return;
        }
        TableBuilder::new(ui)
            .striped(true)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::exact(104.0))
            .column(Column::remainder().at_least(115.0).clip(true))
            .column(Column::remainder().at_least(105.0).clip(true))
            .column(Column::exact(115.0).clip(true))
            .column(Column::exact(54.0))
            .column(Column::exact(72.0))
            .header(24.0, |mut header| {
                for title in ["Дата", "Счёт", "Категория", "Сумма", "Валюта", ""] {
                    header.col(|ui| {
                        ui.strong(title);
                    });
                }
            })
            .body(|body| {
                body.rows(30.0, rows.len(), |mut row| {
                    let entry = &self.journal.entries[rows[row.index()]];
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
                        ui.label(self.journal.accounts[entry.account].currency.code());
                    });
                    row.col(|ui| {
                        if ui.small_button("Удалить").clicked() {
                            self.removal = Some(Removal::Entry(entry.id));
                        }
                    });
                });
            });
    }
}
