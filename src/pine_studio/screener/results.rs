use crate::host::pine::screener::{Observation, Row, Scan};
use crate::ui::kit;
use eframe::egui::{self, Ui};
use egui_extras::{Column, TableBuilder};
use std::cmp::Ordering;

#[derive(Default)]
pub(super) struct View {
    pub(super) open_chart: Option<crate::model::InstrumentId>,
    rules: Vec<Rule>,
    sort: Option<(usize, bool)>,
}

#[derive(Default)]
struct Rule {
    column: usize,
    comparison: usize,
    threshold: f64,
    other_column: Option<usize>,
}

const COMPARISONS: [&str; 5] = ["Above", "Below", "Equals", "Crosses above", "Crosses below"];

impl Rule {
    fn matches(&self, row: &Observation) -> Option<bool> {
        let [previous, current] = *row.values.get(self.column)?;
        let value = current?;
        let [prior_target, target] = match self.other_column {
            Some(index) => *row.values.get(index)?,
            None => [Some(self.threshold); 2],
        };
        let target = target?;
        Some(match self.comparison {
            0 => value > target,
            1 => value < target,
            2 => value == target,
            3 => previous? <= prior_target? && value > target,
            _ => previous? >= prior_target? && value < target,
        })
    }
}

impl View {
    pub(super) fn require_positive(&mut self, column: usize) {
        self.rules = vec![Rule {
            column,
            ..Default::default()
        }];
    }

    fn passes(&self, row: &Observation) -> Option<bool> {
        // Missing inputs cannot prove a match. A known false rule rules out the row.
        let mut outcome = Some(true);
        for rule in &self.rules {
            match rule.matches(row) {
                Some(false) => return Some(false),
                None => outcome = None,
                Some(true) => {}
            }
        }
        outcome
    }

    pub(super) fn filters(&mut self, ui: &mut Ui, columns: &[String]) {
        let comparisons = COMPARISONS.map(str::to_owned);
        let targets: Vec<_> = std::iter::once("Number".to_owned())
            .chain(columns.iter().cloned())
            .collect();
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt("screen-rules")
            .max_height(118.)
            .show(ui, |ui| {
                for (i, rule) in self.rules.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(if i == 0 { "Where" } else { "And" });
                            if let Some(c) = kit::menu_picker(ui, 170., columns, rule.column, true)
                            {
                                rule.column = c;
                            }
                            if let Some(c) =
                                kit::menu_picker(ui, 136., &comparisons, rule.comparison, true)
                            {
                                rule.comparison = c;
                            }
                            if let Some(index) = kit::menu_picker(
                                ui,
                                148.,
                                &targets,
                                rule.other_column.map_or(0, |c| c + 1),
                                true,
                            ) {
                                rule.other_column = index.checked_sub(1);
                            }
                            if rule.other_column.is_none() {
                                ui.add(egui::DragValue::new(&mut rule.threshold).speed(0.1));
                            }
                            if kit::push_button(ui, None, "Remove", true).clicked() {
                                remove = Some(i);
                            }
                        })
                    });
                }
            });
        if let Some(i) = remove {
            self.rules.remove(i);
        }
        if kit::push_button(ui, None, "Add filter", true).clicked() {
            self.rules.push(Rule::default());
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, scan: &Scan, studio: bool) {
        let columns: Vec<String> = scan
            .indicator
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{}. {}", i + 1, c.title))
            .collect();
        if studio {
            self.filters(ui, &columns);
        }
        let mut rows: Vec<_> = scan
            .rows
            .iter()
            .filter(|(_, r)| r.as_ref().is_ok_and(|o| self.passes(o) == Some(true)))
            .collect();
        let errors = scan.rows.iter().filter(|(_, r)| r.is_err()).count();
        let incomplete = scan
            .rows
            .iter()
            .filter(|(_, r)| r.as_ref().is_ok_and(|o| self.passes(o).is_none()))
            .count();
        ui.horizontal_wrapped(|ui| {
            let label = if self.rules.is_empty() {
                "rows"
            } else {
                "matches"
            };
            ui.label(format!(
                "{} {label} · {incomplete} missing filter values · {errors} errors",
                rows.len()
            ));
        });
        if !scan.busy() && rows.is_empty() && errors + incomplete < scan.rows.len() {
            ui.strong("No symbols match your filters");
        }
        if errors > 0 || incomplete > 0 {
            ui.collapsing("Review unavailable results", |ui| {
                egui::ScrollArea::vertical().max_height(96.).show(ui, |ui| {
                    for (id, result) in &scan.rows {
                        match result {
                            Err(err) => {
                                ui.label(format!("{} · {err}", id.key()));
                            }
                            Ok(o) if self.passes(o).is_none() => {
                                ui.label(format!(
                                    "{} · A filter needs more data ({} bars).",
                                    id.key(),
                                    o.bars
                                ));
                            }
                            _ => {}
                        }
                    }
                });
            });
        }
        rows.sort_by(|a, b| {
            let order = self.sort.map_or(Ordering::Equal, |(index, desc)| {
                compare(value(a, index), value(b, index), desc)
            });
            order
                .then_with(|| a.0.source.watchlist_slug().cmp(b.0.source.watchlist_slug()))
                .then_with(|| a.0.symbol.cmp(&b.0.symbol))
        });
        egui::ScrollArea::horizontal()
            .id_salt("screen-table")
            .show(ui, |ui| {
                let table = TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .column(Column::initial(212.).at_least(95.).clip(true))
                    .column(Column::initial(158.).clip(true))
                    .column(Column::exact(46.))
                    .columns(
                        Column::initial(120.).at_least(55.).clip(true),
                        columns.len(),
                    );
                table
                    .header(26., |mut row| {
                        row.col(|ui| {
                            if ui.add(egui::Button::new("Market").frame(false)).clicked() {
                                self.sort = None;
                            }
                        });
                        row.col(|ui| {
                            ui.strong("Bar open (UTC)");
                        });
                        row.col(|ui| {
                            ui.strong("Bars");
                        });
                        for (i, title) in columns.iter().enumerate() {
                            row.col(|ui| {
                                let direction =
                                    self.sort.filter(|(n, _)| *n == i).map(|(_, desc)| desc);
                                let arrow = match direction {
                                    Some(true) => " ↓",
                                    Some(false) => " ↑",
                                    None => "",
                                };
                                if ui
                                    .add(egui::Button::new(format!("{title}{arrow}")).frame(false))
                                    .on_hover_text(format!("Sort by {title}"))
                                    .clicked()
                                {
                                    self.sort = Some((i, !direction.unwrap_or(false)));
                                }
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(24., rows.len(), |mut row| {
                            let (id, Ok(obs)) = rows[row.index()] else {
                                return;
                            };
                            row.col(|ui| {
                                if studio {
                                    ui.label(id.key()).on_hover_text(id.key());
                                } else if ui
                                    .add(egui::Button::new(id.key()).frame(false))
                                    .on_hover_text("Open stock in a chart tab")
                                    .clicked()
                                {
                                    self.open_chart = Some(id.clone());
                                }
                            });
                            row.col(|ui| {
                                ui.label(
                                    crate::format::iso8601(obs.bar_open)[..16].replace('T', " "),
                                );
                            });
                            row.col(|ui| {
                                ui.label(obs.bars.to_string());
                            });
                            for (col, cell) in scan.indicator.columns.iter().zip(&obs.values) {
                                row.col(|ui| {
                                    let text = match cell[1] {
                                        Some(v) if col.condition => {
                                            if v == 1. {
                                                "True · 1".into()
                                            } else {
                                                "False · 0".into()
                                            }
                                        }
                                        Some(v) => crate::format::price(v),
                                        None => "n/a".into(),
                                    };
                                    ui.label(text).on_hover_text(cell[1].map_or_else(
                                        || "No calculated value on this bar".to_owned(),
                                        |v| v.to_string(),
                                    ));
                                });
                            }
                        })
                    });
            });
    }
}

/// Show the watchlist before the first provider response, without inventing indicator values.
pub(super) fn preview(ui: &mut Ui, markets: &[crate::model::InstrumentId], columns: &[String]) {
    egui::ScrollArea::horizontal()
        .id_salt("screen-preview")
        .show(ui, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .column(Column::initial(212.).at_least(95.).clip(true))
                .columns(Column::initial(120.).clip(true), columns.len())
                .header(26., |mut row| {
                    row.col(|ui| {
                        ui.strong("Market");
                    });
                    for title in columns {
                        row.col(|ui| {
                            ui.strong(title);
                        });
                    }
                })
                .body(|body| {
                    body.rows(23., markets.len(), |mut row| {
                        let market = &markets[row.index()];
                        row.col(|ui| {
                            ui.label(market.key());
                        });
                        for _ in columns {
                            row.col(|ui| {
                                ui.weak("—");
                            });
                        }
                    })
                });
        });
}

fn value(row: &Row, column: usize) -> Option<f64> {
    row.1.as_ref().ok()?.values.get(column)?[1]
}
fn compare(a: Option<f64>, b: Option<f64>, descending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) if descending => b.total_cmp(&a),
        (Some(a), Some(b)) => a.total_cmp(&b),
        _ => b.is_some().cmp(&a.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(values: &[[Option<f64>; 2]]) -> Observation {
        Observation {
            bars: 2,
            bar_open: 0,
            values: values.to_vec(),
        }
    }

    #[test]
    fn numeric_and_plot_crosses_use_both_bars_with_exact_boundaries() {
        let record = row(&[[Some(4.), Some(7.)], [Some(4.), Some(6.)]]);
        let mut rule = Rule {
            comparison: 3,
            threshold: 4.,
            ..Default::default()
        };
        assert_eq!(rule.matches(&record), Some(true));
        rule.threshold = 7.;
        assert_eq!(rule.matches(&record), Some(false));
        rule.other_column = Some(1);
        assert_eq!(rule.matches(&record), Some(true));
        rule.column = 1;
        rule.other_column = Some(0);
        rule.comparison = 4;
        assert_eq!(rule.matches(&record), Some(true));
        assert_eq!(
            rule.matches(&row(&[[None, Some(7.)], [Some(4.), Some(6.)]])),
            None
        );
    }

    #[test]
    fn missing_values_never_pass_a_filter_and_sort_last_in_either_direction() {
        let mut view = View::default();
        view.rules.push(Rule {
            comparison: 3,
            ..Default::default()
        });
        let unknown = row(&[[None, Some(0.)]]);
        assert_eq!(view.passes(&unknown), None);
        view.rules.push(Rule::default());
        assert_eq!(view.passes(&unknown), Some(false));
        for desc in [true, false] {
            assert_eq!(compare(None, Some(0.), desc), Ordering::Greater);
            assert_eq!(compare(Some(0.), None, desc), Ordering::Less);
        }
    }
}
