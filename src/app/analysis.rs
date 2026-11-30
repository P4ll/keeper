use super::export::{self, ExportFormat};
use crate::ledger::report::{Filters, Period, Report};
use crate::ledger::{Journal, Kind};
use chrono::{Local, NaiveDate};
use std::{mem, path::Path};

#[derive(Clone)]
pub(crate) enum AnalysisAction {
    Period(Period),
    From(String),
    To(String),
    Kind(Option<Kind>),
    Category(i64, bool),
}

#[derive(Default)]
pub(crate) struct Analysis {
    pub(crate) filters: Filters,
    pub(crate) report: Report,
    as_of: Option<NaiveDate>,
    pub(crate) export_status: Option<Result<String, String>>,
}

impl Analysis {
    pub(super) fn invalidate(&mut self) {
        self.as_of = None;
    }

    pub(crate) fn refresh(&mut self, journal: &Journal) {
        let today = Local::now().date_naive();
        if self.as_of != Some(today) {
            self.report.rebuild(journal, &self.filters, today);
            self.as_of = Some(today);
        }
    }

    pub(crate) fn update(&mut self, action: AnalysisAction) -> bool {
        let changed = match action {
            AnalysisAction::Period(value) => mem::replace(&mut self.filters.period, value) != value,
            AnalysisAction::From(value) => {
                mem::replace(&mut self.filters.from, value) != self.filters.from
            }
            AnalysisAction::To(value) => {
                mem::replace(&mut self.filters.to, value) != self.filters.to
            }
            AnalysisAction::Kind(value) => mem::replace(&mut self.filters.kind, value) != value,
            AnalysisAction::Category(id, true) => self.filters.hidden_categories.remove(&id),
            AnalysisAction::Category(id, false) => self.filters.hidden_categories.insert(id),
        };
        if changed {
            self.invalidate();
        }
        changed
    }

    pub(crate) fn prepare_export(&mut self, journal: &Journal) -> Option<NaiveDate> {
        self.refresh(journal);
        self.export_status = None;
        self.report.error.is_none().then_some(self.as_of).flatten()
    }

    pub(crate) fn export(&mut self, format: ExportFormat, journal: &Journal, path: &Path) {
        self.export_status = Some(
            export::save(path, format, journal, &self.report)
                .map(|()| {
                    let name = path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy();
                    format!("Сохранено: {name}")
                })
                .map_err(|error| format!("Не удалось экспортировать: {error}")),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_updates_invalidate_the_report_only_when_changed() {
        let journal = Journal::default();
        let mut analysis = Analysis::default();
        analysis.refresh(&journal);

        assert!(!analysis.update(AnalysisAction::Period(Period::All)));
        assert!(analysis.as_of.is_some());
        assert!(analysis.update(AnalysisAction::Period(Period::Custom)));
        assert!(analysis.as_of.is_none());
        analysis.refresh(&journal);
        assert!(analysis.report.error.is_some());

        assert!(analysis.update(AnalysisAction::From("2026-01-01".into())));
        assert!(analysis.update(AnalysisAction::To("2026-01-01".into())));
        analysis.refresh(&journal);
        assert!(analysis.report.error.is_none());
    }
}
