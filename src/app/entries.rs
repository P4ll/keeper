use super::{Keeper, Removal, format_amount, theme};
use crate::ledger::{Change, Kind};
use chrono::Local;
use eframe::egui;
use egui_extras::{Column, TableBuilder};

impl Keeper {
    pub(super) fn entry_form(&mut self, ui: &mut egui::Ui) {
        let Some(mut account) = self
            .journal
            .accounts
            .iter()
            .find(|account| Some(account.id) == self.entry_account)
        else {
            ui.heading("Новая операция");
            ui.weak("Создайте или верните из архива счёт, чтобы добавить операцию.");
            return;
        };
        let previous_kind = self.entry_kind;
        ui.horizontal(|ui| {
            ui.heading("Новая операция");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.selectable_value(&mut self.entry_kind, Kind::Income, Kind::Income.label());
                ui.selectable_value(&mut self.entry_kind, Kind::Expense, Kind::Expense.label());
            });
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
        ui.columns(3, |cols| {
            let label = cols[0]
                .horizontal(|ui| ui.label("Дата (ГГГГ-ММ-ДД)"))
                .inner;
            cols[0]
                .add(egui::TextEdit::singleline(&mut self.entry_date).desired_width(f32::INFINITY))
                .labelled_by(label.id);
            let label = cols[1].horizontal(|ui| ui.label("Время (ЧЧ:ММ)")).inner;
            cols[1]
                .add(egui::TextEdit::singleline(&mut self.entry_time).desired_width(f32::INFINITY))
                .labelled_by(label.id);
            let label = cols[2]
                .horizontal(|ui| {
                    let label = ui.label("Сумма");
                    ui.weak(account.currency.code());
                    label
                })
                .inner;
            cols[2]
                .add(
                    egui::TextEdit::singleline(&mut self.entry_amount)
                        .desired_width(f32::INFINITY)
                        .hint_text("0,00"),
                )
                .labelled_by(label.id);
        });
        if theme::primary(ui, "Добавить операцию").clicked() {
            let result = self.ledger.change(Change::AddEntry {
                account_id: account.id,
                kind: self.entry_kind,
                date: &self.entry_date,
                time: &self.entry_time,
                amount: &self.entry_amount,
                category: self.entry_category.unwrap_or_default(),
            });
            if self.accept(result) {
                self.entry_amount.clear();
                self.entry_time = Local::now().format("%H:%M").to_string();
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
        ui.add_space(3.0);
        TableBuilder::new(ui)
            .striped(true)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::exact(138.0))
            .column(Column::remainder().at_least(90.0).clip(true))
            .column(Column::remainder().at_least(86.0).clip(true))
            .column(Column::exact(104.0).clip(true))
            .column(Column::exact(52.0))
            .column(Column::exact(65.0))
            .header(24.0, |mut header| {
                for title in ["Дата и время", "Счёт", "Категория", "Сумма", "Валюта", ""] {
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
                        ui.weak(entry.time.as_deref().unwrap_or("—"));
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
                        let (sign, color) = if entry.kind == Kind::Expense {
                            ('−', theme::EXPENSE)
                        } else {
                            ('+', theme::INCOME)
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{sign}{}",
                                    format_amount(i128::from(entry.amount))
                                ))
                                .monospace()
                                .color(color),
                            )
                            .truncate(),
                        );
                    });
                    row.col(|ui| {
                        ui.label(self.journal.accounts[entry.account].currency.code());
                    });
                    row.col(|ui| {
                        if ui
                            .add(egui::Button::new("Удалить").small().frame(false))
                            .clicked()
                        {
                            self.removal = Some(Removal::Entry(entry.id));
                        }
                    });
                });
            });
    }
}
