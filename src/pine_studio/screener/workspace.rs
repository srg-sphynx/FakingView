//! Standalone screening surface for a chart layout. Pine Studio is optional.
use super::{Screener, results};
use crate::host::pine::screener::{BREAKOUT, Indicator, NSE_EXAMPLE};
use crate::model::pine::{bundled, script::ScriptType};
use crate::pine::compiler::program::InputSchema;
use crate::pine_studio::inputs::{self, InputValues};
use crate::service::work_queue::{self, Pending};
use crate::store::SharedStore;
use crate::ui::{kit, pine::script_catalog, theme};
use eframe::egui;

struct Schema {
    columns: Vec<String>,
    inputs: InputSchema,
}

pub(crate) struct WorkspaceScreen {
    screen: Screener,
    selected: String,
    preview_source: String,
    preview_symbols: Vec<crate::model::InstrumentId>,
    schema: Option<Result<Schema, String>>,
    loading: Option<Pending<Result<Schema, String>>>,
    overrides: InputValues,
}

impl Default for WorkspaceScreen {
    fn default() -> Self {
        Self {
            screen: Screener {
                symbols: NSE_EXAMPLE.to_owned(),
                list_name: Some("10 NSE stocks · INDmoney".into()),
                timeframe: "5m".into(),
                depth: 120,
                ..Default::default()
            },
            selected: "range-breakout".into(),
            preview_source: String::new(),
            preview_symbols: Vec::new(),
            schema: None,
            loading: None,
            overrides: Default::default(),
        }
    }
}

impl WorkspaceScreen {
    pub fn visible(&self) -> bool {
        self.screen.visible
    }

    pub fn open(&mut self, ctx: &egui::Context, store: SharedStore) {
        self.screen.visible = true;
        self.screen.load_watchlists(ctx, store);
    }

    pub(crate) fn markets(&self) -> Vec<crate::model::InstrumentId> {
        super::screener::markets(&self.screen.symbols).unwrap_or_default()
    }

    pub(crate) fn chart_request(&mut self) -> Option<crate::model::InstrumentId> {
        self.screen.results.open_chart.take()
    }

    pub(crate) fn add_stock(&mut self, id: crate::model::InstrumentId) {
        if self.markets().iter().any(|item| item.key() == id.key()) {
            return;
        }
        if !self.screen.symbols.trim().is_empty() {
            self.screen.symbols.push('\n');
        }
        self.screen
            .symbols
            .push_str(&format!("{}:{}", id.source.watchlist_slug(), id.symbol));
        self.screen.list_name = Some("Custom stocks".into());
        self.screen.reset_results();
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> bool {
        let mut search = false;
        ui.horizontal(|ui| {
            ui.heading("Pine Screener");
            search = kit::push_button(
                ui,
                Some(crate::ui::icons::Icon::Magnifier),
                "Search by company or ticker",
                true,
            )
            .on_hover_text("Search by company name or ticker (⌘K / Ctrl+K)")
            .clicked();
        });
        ui.separator();
        self.screen.source_picker(ui, false);
        let saved = script_catalog::scripts(ui.ctx());
        let mut choices = vec![("range-breakout", "Range breakout", BREAKOUT)];
        choices.extend(bundled::ALL.iter().map(|s| (s.id, s.name, s.source)));
        choices.extend(
            saved
                .iter()
                .filter(|s| s.script_type == ScriptType::Indicator)
                .map(|s| (s.id.as_str(), s.name.as_str(), s.source.as_str())),
        );
        let names: Vec<_> = choices.iter().map(|s| s.1.to_owned()).collect();
        let mut idx = choices
            .iter()
            .position(|s| s.0 == self.selected)
            .unwrap_or(0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Indicator");
            if let Some(i) = kit::menu_picker(ui, 230., &names, idx, true) {
                idx = i;
            }
        });
        let (id, _, source) = choices[idx];
        if self.selected != id || self.screen.source != source {
            self.selected = id.into();
            self.screen.source = source.into();
            self.screen.reset_results();
            self.screen.results = results::View::default();
            self.schema = None;
            self.overrides.clear();
            let text = source.to_owned();
            self.loading = Some(work_queue::start(Some(ui.ctx()), move || {
                let indicator = Indicator::compile(&text, Default::default())?;
                Ok(Schema {
                    columns: indicator.columns.iter().map(|c| c.title.clone()).collect(),
                    inputs: indicator.input_schema().clone(),
                })
            }));
        }
        if let Some(meta) = self
            .loading
            .as_mut()
            .and_then(|j| j.poll_or(|| Err("Could not read the indicator.".into())))
        {
            if self.selected == "range-breakout"
                && let Ok(schema) = &meta
                && let Some(i) = schema.columns.iter().position(|c| c == "Breakout")
            {
                self.screen.results.require_positive(i);
            }
            self.schema = Some(meta);
            self.loading = None;
        }
        if let Some(Ok(schema)) = &self.schema {
            if !schema.inputs.inputs.is_empty() {
                ui.collapsing("Indicator inputs", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(156.)
                        .show(ui, |ui| {
                            for edit in inputs::cards(ui, &schema.inputs, &self.overrides) {
                                inputs::apply_edit(&mut self.overrides, &schema.inputs, edit);
                                self.screen.reset_results();
                            }
                        });
                });
            }
            self.screen.results.filters(ui, &schema.columns);
        } else if let Some(Err(err)) = &self.schema {
            ui.colored_label(theme::DOWN, err);
        }
        self.screen.controls(
            ui,
            source,
            &self.overrides,
            false,
            matches!(self.schema, Some(Ok(_))),
        );
        if self.screen.scan.is_none()
            && let Some(Ok(schema)) = &self.schema
        {
            if self.preview_source != self.screen.symbols {
                self.preview_source.clone_from(&self.screen.symbols);
                self.preview_symbols =
                    super::screener::markets(&self.preview_source).unwrap_or_default();
            }
            ui.separator();
            results::preview(ui, &self.preview_symbols, &schema.columns);
        }
        search
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::render_tests::Screen;

    #[test]
    fn picked_stocks_keep_the_market_and_provider_and_run_once() {
        use crate::model::{DataSource, InstrumentId};
        let mut page = WorkspaceScreen::default();
        page.screen.symbols.clear();
        let stock = InstrumentId::new(DataSource::IndMoney, "NSE:INFY");
        page.add_stock(stock.clone());
        page.add_stock(stock.clone());
        let kite = InstrumentId::new(DataSource::Kite, "NSE:INFY");
        page.add_stock(kite.clone());
        assert_eq!(page.markets(), [stock, kite]);
    }

    #[test]
    fn workspace_loads_breakout_inputs_and_filters_without_an_editor() {
        let mut page = WorkspaceScreen::default();
        page.screen.visible = true;
        let mut renderer = Screen::new(egui::vec2(960., 620.));
        let start = std::time::Instant::now();
        loop {
            let frame = renderer.run(vec![], |ui| {
                page.show(ui);
            });
            if let Some(schema) = &page.schema {
                let schema = schema.as_ref().unwrap();
                assert_eq!(schema.columns[4], "Breakout");
                assert_eq!(schema.inputs.inputs.len(), 1);
                assert_eq!(
                    super::super::screener::markets(&page.screen.symbols)
                        .unwrap()
                        .len(),
                    10
                );
                renderer.save("workspace-pine-screener", frame);
                break;
            }
            assert!(start.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
