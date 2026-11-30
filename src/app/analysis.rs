use super::export::{self, ExportFormat};
use super::{format_amount, theme};
use crate::ledger::report::{Filters, Period, Report};
use crate::ledger::{Currency, Journal, Kind};
use chrono::{Local, NaiveDate};
use eframe::egui;
use egui::containers::menu::{MenuButton, MenuConfig};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Analysis {
    filters: Filters,
    pub(super) report: Report,
    as_of: Option<NaiveDate>,
    export_status: Option<Result<PathBuf, String>>,
}

impl Analysis {
    pub(super) fn invalidate(&mut self) {
        self.as_of = None;
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, journal: &Journal) {
        let export_format = ui
            .horizontal(|ui| {
                ui.heading("Аналитика");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    MenuButton::new("Экспорт…")
                        .ui(ui, |ui| {
                            for format in ExportFormat::ALL {
                                if ui.button(format.label()).clicked() {
                                    ui.close();
                                    return Some(format);
                                }
                            }
                            None
                        })
                        .1
                        .and_then(|response| response.inner)
                })
                .inner
            })
            .inner;
        ui.add_space(3.0);
        let changed = self.controls(ui, journal);
        let today = Local::now().date_naive();
        if changed || self.as_of != Some(today) {
            self.report.rebuild(journal, &self.filters, today);
            self.as_of = Some(today);
        }

        if let Some(format) = export_format {
            self.export_status = None;
            if self.report.error.is_none()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Экспорт аналитики Keeper")
                    .set_file_name(format!("keeper-{today}.{}", format.extension()))
                    .add_filter(format.label(), &[format.extension()])
                    .save_file()
            {
                self.export_status = Some(match export::save(&path, format, journal, &self.report) {
                    Ok(()) => Ok(path),
                    Err(error) => Err(format!("Не удалось экспортировать: {error}")),
                });
            }
        }
        if let Some(status) = &self.export_status {
            match status {
                Ok(path) => {
                    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                    ui.weak(format!("Сохранено: {name}"));
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            }
        }
        if let Some(error) = self.report.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        } else if !self.report.rows.is_empty() {
            let income = self.filters.shows_kind(Kind::Income);
            let expense = self.filters.shows_kind(Kind::Expense);
            ui.add_space(6.0);
            egui::Grid::new("filtered-currency-totals")
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    ui.strong("Валюта");
                    if income {
                        ui.weak("Доходы");
                    }
                    if expense {
                        ui.weak("Расходы");
                    }
                    if income && expense {
                        ui.weak("Разница");
                    }
                    ui.end_row();
                    for currency in Currency::ALL {
                        if let Some(totals) = self.report.totals(currency) {
                            ui.strong(currency.code());
                            if income {
                                ui.label(
                                    egui::RichText::new(format_amount(totals.income))
                                        .monospace()
                                        .color(theme::INCOME),
                                );
                            }
                            if expense {
                                ui.label(
                                    egui::RichText::new(format_amount(totals.expense))
                                        .monospace()
                                        .color(theme::EXPENSE),
                                );
                            }
                            if income && expense {
                                ui.monospace(format_amount(totals.income - totals.expense));
                            }
                            ui.end_row();
                        }
                    }
                });
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, journal: &Journal) -> bool {
        let mut changed = false;
        let filters = &mut self.filters;
        ui.horizontal(|ui| {
            let label = ui.label("Период");
            egui::ComboBox::from_id_salt("report-period")
                .width(185.0)
                .selected_text(filters.period.label())
                .show_ui(ui, |ui| {
                    for period in Period::ALL {
                        let response =
                            ui.selectable_value(&mut filters.period, period, period.label());
                        changed |= response.changed();
                        if response.clicked() {
                            ui.close();
                        }
                    }
                })
                .response
                .labelled_by(label.id);
        });
        if filters.period == Period::Custom {
            ui.horizontal(|ui| {
                for (label, value) in [("С", &mut filters.from), ("По", &mut filters.to)] {
                    let label = ui.label(label);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(value)
                                .hint_text("ГГГГ-ММ-ДД")
                                .desired_width(115.0),
                        )
                        .labelled_by(label.id)
                        .changed();
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            for (kind, label) in [
                (None, "Доходы и расходы"),
                (Some(Kind::Income), "Только доходы"),
                (Some(Kind::Expense), "Только расходы"),
            ] {
                changed |= ui.radio_value(&mut filters.kind, kind, label).changed();
            }
            MenuButton::new("Категории")
                .config(
                    MenuConfig::new()
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
                )
                .ui(ui, |ui| {
                    ui.set_width(260.0);
                    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        for (kind, label) in [(Kind::Income, "Доходы"), (Kind::Expense, "Расходы")] {
                            if !filters.shows_kind(kind) {
                                continue;
                            }
                            let hidden = &mut filters.hidden_categories;
                            ui.push_id(kind as usize, |ui| {
                                ui.strong(label);
                                ui.horizontal_wrapped(|ui| {
                                    for category in &journal.categories {
                                        if category.kind != kind {
                                            continue;
                                        }
                                        let mut visible = !hidden.contains(&category.id);
                                        if ui.checkbox(&mut visible, &category.name).changed() {
                                            if visible {
                                                hidden.remove(&category.id);
                                            } else {
                                                hidden.insert(category.id);
                                            }
                                            changed = true;
                                        }
                                    }
                                });
                            });
                        }
                    });
                });
        });
        changed
    }
}
