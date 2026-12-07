//! The active editor indicator evaluated over a watchlist or exchange-qualified symbols.

mod results;
mod workspace;
pub(crate) use workspace::WorkspaceScreen;
#[cfg(test)]
mod tests;

use crate::host::pine::screener::{self, Indicator, Scan, Settings};
use crate::model::{
    Timeframe,
    watchlist::{Watchlist, text},
};
use crate::pine_studio::{PineStudio, inputs::InputValues};
use crate::service::work_queue::{self, Pending};
use crate::ui::{icons::Icon, kit, theme};
use eframe::egui::{self, Ui};

type Lists = Vec<(String, String)>;

pub(super) struct Screener {
    pub visible: bool,
    lists_job: Option<Pending<Result<Lists, String>>>,
    lists: Lists,
    symbols: String,
    list_name: Option<String>,
    edit_symbols: bool,
    timeframe: String,
    depth: usize,
    through: String,
    preparing: Option<Pending<Result<Scan, String>>>,
    scan: Option<Scan>,
    error: Option<String>,
    list_error: Option<String>,
    results: results::View,
    source: String,
    preset: Option<&'static str>,
    inputs: InputValues,
}

impl Default for Screener {
    fn default() -> Self {
        Self {
            visible: false,
            lists_job: None,
            lists: Vec::new(),
            symbols: String::new(),
            list_name: None,
            edit_symbols: false,
            timeframe: "1D".into(),
            depth: 500,
            through: String::new(),
            preparing: None,
            scan: None,
            error: None,
            list_error: None,
            results: Default::default(),
            source: String::new(),
            preset: None,
            inputs: Default::default(),
        }
    }
}

impl PineStudio {
    pub(super) fn toggle_screener(&mut self, ctx: &egui::Context) {
        let screen = &mut self.screener;
        screen.visible = !screen.visible;
        if !screen.visible {
            screen.cancel();
            return;
        }
        screen.load_watchlists(ctx, self.shared.clone());
    }
}

impl Screener {
    fn load_watchlists(&mut self, ctx: &egui::Context, store: crate::store::SharedStore) {
        let screen = self;
        screen.list_error = None;
        screen.lists.clear();
        screen.lists_job = Some(work_queue::start(Some(ctx), move || {
            let lists = crate::lock::lock(&store)
                .documents_strict::<Watchlist>("watchlist")
                .map_err(|e| e.to_string())?;
            Ok(lists
                .iter()
                .map(|list| (list.name.clone(), text::export(list)))
                .collect())
        }));
    }
}

impl Screener {
    fn cancel(&mut self) {
        self.preparing = None;
        if let Some(scan) = &mut self.scan {
            scan.cancel();
        }
    }

    fn reset_results(&mut self) {
        self.preparing = None;
        self.scan = None;
        self.error = None;
    }

    pub(super) fn show(&mut self, ui: &mut Ui, editor: Option<(&str, &str)>, inputs: &InputValues) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            ui.heading("Pine Screener");
            let presets: Vec<_> = ["macd", "atr", "stochastic", "donchian-channels"]
                .into_iter()
                .filter_map(crate::model::pine::bundled::find)
                .collect();
            let mut labels: Vec<_> = editor
                .iter()
                .map(|(name, _)| format!("Editor · {name}"))
                .collect();
            labels.extend(presets.iter().map(|p| p.name.to_string()));
            let offset = usize::from(editor.is_some());
            let mut selected = self
                .preset
                .and_then(|id| presets.iter().position(|p| p.id == id))
                .map_or(0, |i| i + offset);
            ui.horizontal(|ui| {
                ui.label("Indicator");
                if let Some(index) = kit::menu_picker(ui, 230., &labels, selected, true) {
                    selected = index;
                    self.preset = index.checked_sub(offset).map(|i| presets[i].id);
                }
            });
            let defaults = InputValues::default();
            let (source, values) = match (selected, editor) {
                (0, Some((_, source))) => (source, inputs),
                _ => (presets[selected - offset].source, &defaults),
            };
            if self.source != source || self.inputs != *values {
                self.reset_results();
                self.results = Default::default();
                self.source = source.to_owned();
                self.inputs.clone_from(values);
            }
            self.controls(ui, source, values, true, true);
        });
    }

    fn source_picker(&mut self, ui: &mut Ui, studio: bool) {
        let mut changed = false;
        let busy = self.preparing.is_some() || self.scan.as_ref().is_some_and(Scan::busy);
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Symbols");
                let mut names: Vec<_> = self.lists.iter().map(|(n, _)| n.clone()).collect();
                if !studio {
                    names.push("10 NSE stocks · INDmoney".into());
                }
                let hint = self.list_name.as_deref().unwrap_or("Load watchlist");
                if let Some(i) = kit::menu_picker_hinted(
                    ui,
                    205.,
                    &names,
                    names.iter().position(|n| n == hint).unwrap_or(usize::MAX),
                    !names.is_empty(),
                    hint,
                ) {
                    self.symbols = self.lists.get(i).map_or_else(
                        || screener::NSE_EXAMPLE.to_owned(),
                        |(_, symbols)| symbols.clone(),
                    );
                    self.list_name = Some(names[i].clone());
                    changed = true;
                }
                if !studio && kit::push_button(ui, None, "Edit symbols", true).clicked() {
                    self.edit_symbols = !self.edit_symbols;
                }
                if !studio
                    && !self.symbols.is_empty()
                    && kit::push_button(ui, None, "Clear stocks", true).clicked()
                {
                    self.symbols.clear();
                    self.list_name = Some("Custom stocks".into());
                    changed = true;
                }
                if self.lists_job.is_some() {
                    ui.add(kit::loading::LoadingIndicator::new().size(14.));
                }
            });
            if let Some(err) = &self.list_error {
                ui.colored_label(theme::DOWN, err);
            }
            if studio || self.edit_symbols {
                egui::ScrollArea::vertical()
                    .id_salt("screen-symbols")
                    .max_height(84.)
                    .show(ui, |ui| {
                        if ui
                        .add(
                            egui::TextEdit::multiline(&mut self.symbols)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .hint_text(
                                    "NSE:INFY, GROWW:NSE:RELIANCE, INDMONEY:BSE:INFY, NASDAQ:AAPL",
                                ),
                        )
                        .changed()
                    {
                        self.list_name = None;
                        changed = true;
                    }
                    });
            }
        });
        if changed {
            self.reset_results();
        }
    }

    fn controls(
        &mut self,
        ui: &mut Ui,
        source: &str,
        inputs: &InputValues,
        studio: bool,
        ready: bool,
    ) {
        if let Some(result) = self
            .lists_job
            .as_mut()
            .and_then(|j| j.poll_or(|| Err("Watchlists could not be loaded.".into())))
        {
            self.lists_job = None;
            match result {
                Ok(lists) => self.lists = lists,
                Err(err) => self.list_error = Some(err),
            }
        }
        if let Some(result) = self
            .preparing
            .as_mut()
            .and_then(|j| j.poll_or(|| Err("The Pine compiler stopped.".into())))
        {
            self.preparing = None;
            match result {
                Ok(scan) => self.scan = Some(scan),
                Err(err) => self.error = Some(err),
            }
        }
        if let Some(scan) = &mut self.scan {
            scan.poll(ui.ctx());
        }
        let busy = self.preparing.is_some() || self.scan.as_ref().is_some_and(Scan::busy);
        ui.add_space(8.);
        if studio {
            self.source_picker(ui, true);
        }
        let mut changed = false;
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Interval");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut self.timeframe).desired_width(54.))
                    .changed();
                ui.label("Through (UTC)");
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.through)
                            .desired_width(105.)
                            .hint_text("YYYY-MM-DD"),
                    )
                    .changed();
                ui.label("History");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut self.depth)
                            .range(2..=5000)
                            .suffix(" bars"),
                    )
                    .changed();
            });
        });
        if changed {
            self.reset_results();
        }
        ui.horizontal(|ui| {
            if busy {
                if kit::push_button(ui, None, "Cancel", true).clicked() {
                    self.cancel();
                }
                ui.add(kit::loading::LoadingIndicator::new().size(16.));
            } else if kit::push_button(
                ui,
                Some(Icon::Filter),
                if studio { "Run screen" } else { "Scan" },
                ready,
            )
            .clicked()
            {
                self.start(ui.ctx(), source, inputs);
            }
            if let Some(scan) = &self.scan {
                let status = if scan.busy() {
                    "Scanning"
                } else if scan.rows.len() < scan.total {
                    "Cancelled"
                } else {
                    "Complete"
                };
                ui.label(format!(
                    "{status} · {} / {} symbols · cutoff {}",
                    scan.rows.len(),
                    scan.total,
                    crate::format::iso8601(scan.settings.cutoff)
                ));
            } else if self.preparing.is_some() {
                ui.label("Preparing indicator…");
            } else {
                ui.weak("Uses closed candle buckets and your indicator inputs.");
            }
        });
        if let Some(err) = &self.error {
            ui.colored_label(theme::DOWN, err);
        }
        if let Some(scan) = &self.scan {
            ui.separator();
            self.results.show(ui, scan, studio);
        }
    }

    fn start(&mut self, ctx: &egui::Context, source: &str, inputs: &InputValues) {
        self.reset_results();
        let timeframe = match Timeframe::parse(&self.timeframe) {
            Ok(tf) => tf,
            Err(err) => {
                self.error = Some(err.to_string());
                return;
            }
        };
        let cutoff = match cutoff(&self.through, crate::service::now_ms()) {
            Ok(cutoff) => cutoff,
            Err(err) => {
                self.error = Some(err.into());
                return;
            }
        };
        let settings = Settings {
            timeframe,
            depth: self.depth,
            cutoff,
        };
        let symbols = self.symbols.clone();
        let source = source.to_owned();
        let inputs = inputs.clone();
        self.preparing = Some(work_queue::start(Some(ctx), move || {
            let markets = screener::markets(&symbols)?;
            Ok(Scan::new(
                Indicator::compile(&source, inputs)?,
                settings,
                markets,
            ))
        }));
    }
}

/// A date includes its entire UTC day. Today stops at the instant the scan starts.
fn cutoff(text: &str, now: i64) -> Result<i64, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(now);
    }
    let invalid = "Enter a valid UTC date as YYYY-MM-DD.";
    if text.len() != 10
        || !text.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 4 | 7) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(invalid);
    }
    let start = crate::format::parse_iso8601(&format!("{text}T00:00:00Z")).ok_or(invalid)?;
    if !crate::format::iso8601(start).starts_with(text) {
        return Err(invalid);
    }
    if start > now {
        return Err("The scan date is in the future.");
    }
    Ok((start + 86_400_000).min(now))
}
