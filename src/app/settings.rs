use super::Keeper;
use crate::database::DatabaseSettings;
use crate::ledger::Result;
use chrono::Local;
use eframe::egui;
use rfd::FileDialog;
use std::path::PathBuf;

pub(super) struct Settings {
    database: DatabaseSettings,
    status: Option<std::result::Result<String, String>>,
}

impl Settings {
    pub(super) fn load(dir: PathBuf) -> Result<(Self, Option<Keeper>)> {
        let (database, opened) = DatabaseSettings::load(dir)?;
        let (keeper, status) = match opened {
            Ok((ledger, journal)) => (Some(Keeper::new(ledger, journal)), None),
            Err(error) => (None, Some(Err(format!("Рабочая база недоступна: {error}")))),
        };
        Ok((Self { database, status }, keeper))
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, keeper: &mut Option<Keeper>) -> bool {
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(18))
            .show(ctx, |ui| {
                let back = ui
                    .horizontal(|ui| {
                        ui.heading(egui::RichText::new("Настройки").size(29.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled(keeper.is_some(), egui::Button::new("К журналу"))
                                .clicked()
                        })
                        .inner
                    })
                    .inner;
                ui.add_space(16.0);

                ui.heading("Расположение базы");
                ui.label(
                    egui::RichText::new(self.database.path().display().to_string()).monospace(),
                );
                ui.weak("Keeper записывает операции в этот файл.");
                if ui.button("Выбрать файл…").clicked()
                    && let Some(path) = FileDialog::new()
                        .set_title("Выбор рабочей базы Keeper")
                        .pick_file()
                {
                    self.status = Some(
                        self.database
                            .select(&path)
                            .map(|(ledger, journal)| {
                                *keeper = Some(Keeper::new(ledger, journal));
                                "Рабочая база изменена.".into()
                            })
                            .map_err(|error| format!("Не удалось открыть базу: {error}")),
                    );
                    ctx.request_repaint();
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);
                ui.heading("Импорт базы");
                ui.weak("Открывает отдельную копию базы. Исходный файл и прежняя база сохраняются; данные не объединяются.");
                if ui.button("Импортировать…").clicked()
                    && let Some(path) = FileDialog::new().set_title("Импорт базы Keeper").pick_file()
                {
                    self.status = Some(
                        self.database
                            .import(&path)
                            .map(|(ledger, journal)| {
                                *keeper = Some(Keeper::new(ledger, journal));
                                "Импортированная копия стала рабочей базой.".into()
                            })
                            .map_err(|error| format!("Не удалось импортировать базу: {error}")),
                    );
                    ctx.request_repaint();
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);
                ui.heading("Экспорт базы");
                ui.weak("Сохраняет полную копию SQLite. Укажите имя нового файла.");
                let active = keeper.as_ref();
                if ui
                    .add_enabled(active.is_some(), egui::Button::new("Экспортировать…"))
                    .clicked()
                    && let Some(active) = active
                    && let Some(path) = FileDialog::new()
                        .set_title("Экспорт базы Keeper")
                        .set_file_name(format!("keeper-{}.sqlite3", Local::now().date_naive()))
                        .add_filter("База SQLite", &["sqlite3"])
                        .save_file()
                {
                    self.status = Some(
                        active.ledger.export(&path)
                            .map(|()| format!("Сохранено: {}", path.display()))
                            .map_err(|error| format!("Не удалось экспортировать базу: {error}")),
                    );
                }

                if let Some(status) = &self.status {
                    ui.add_space(12.0);
                    match status {
                        Ok(message) => {
                            ui.label(message);
                        }
                        Err(error) => {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    }
                }
                back
            })
            .inner
    }
}
