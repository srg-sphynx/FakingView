//! The Pine Screener: one Pine indicator run over a list of symbols on their last closed bar, its
//! outputs filtered and ranked in a table. The Screener tab shows it full size with charts a click
//! away; Pine Studio shows it beside the editor, with the editor's script as one of the indicators.
//!
//! Top to bottom: the bar (symbols, indicator, timeframe, inputs, columns, export), the filter
//! strip with the Scan button, a summary line, then the results. Filters and ranking act on the
//! scan in memory at once; changing the symbols, indicator, inputs or timeframe marks the results
//! stale until the next scan.

mod filters;
mod summary;
mod table;
#[cfg(test)]
mod tests;
mod toolbar;

use crate::host::pine::screener::{self as engine, Indicator, OutputKind, Scan, Settings};
use crate::model::pine::bundled;
use crate::model::screener::config::{IndicatorRef, ListRef, SETTING_KEY, ScreenConfig, SortKey};
use crate::model::screener::filter::{self, Filter, Pair};
use crate::model::screener::{preset, universe};
use crate::model::watchlist::{Watchlist, text};
use crate::model::{InstrumentId, Timeframe};
use crate::pine::compiler::program::InputSchema;
use crate::pine_studio::inputs::{self, InputEdit, InputValues};
use crate::service::work_queue::{self, Pending};
use crate::store::SharedStore;
use crate::ui::kit;
use crate::ui::theme;
use eframe::egui::{self, Ui, UiBuilder, vec2};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// The editor's script, offered as an indicator while the page sits in Pine Studio.
pub struct EditorScript<'a> {
    pub name: &'a str,
    pub source: &'a str,
    pub inputs: &'a InputValues,
}

/// An indicator output as the page lists it.
#[derive(Clone, Debug)]
pub(crate) struct Output {
    pub title: String,
    pub kind: OutputKind,
    pub hidden: bool,
}

struct Schema {
    outputs: Vec<Output>,
    inputs: InputSchema,
}

/// What a scan was asked for; results are stale once the page asks for something else.
#[derive(Clone, PartialEq)]
struct ScanKey {
    source: String,
    inputs: InputValues,
    timeframe: Timeframe,
    depth: usize,
    markets: Vec<String>,
}

/// A watchlist by name, parsed.
type Lists = Vec<(String, Vec<InstrumentId>)>;

/// How long the page waits after the last change before saving the screen.
const SAVE_DELAY: Duration = Duration::from_millis(800);
/// Output columns shown before the user picks, as on TradingView.
const DEFAULT_COLUMNS: usize = 10;

/// The popover open over the page. A popover, not an egui popup: egui keeps one popup open at a
/// time, and these hold pickers that open menus of their own.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Panel {
    /// The editor of the filter at this index.
    Filter(usize),
    Inputs,
}

pub struct ScreenerPage {
    config: ScreenConfig,
    /// Rows open a chart tab: the Screener tab's page does, Pine Studio's does not.
    opens_charts: bool,
    /// Where the screen is saved; Pine Studio's page keeps its screen for the session only.
    store: Option<SharedStore>,
    loading_config: Option<Pending<Option<ScreenConfig>>>,
    saved: Option<ScreenConfig>,
    save_due: Option<Instant>,
    saving: Option<Pending<()>>,
    lists_job: Option<Pending<Result<Lists, String>>>,
    watchlists: Lists,
    list_error: Option<String>,
    /// A saved script's source, read when it was picked.
    saved_source: Option<(String, String)>,
    overrides: InputValues,
    schema: Option<Result<Schema, String>>,
    schema_source: String,
    compiling: Option<Pending<Result<Schema, String>>>,
    preparing: Option<Pending<Result<Scan, String>>>,
    scan: Option<Scan>,
    scan_key: Option<ScanKey>,
    scan_error: Option<String>,
    /// When the scan started, for the summary line.
    scanned_at: Option<i64>,
    /// `egui` time the current scan started, so a click repeated on the Scan button does not
    /// land on the Cancel button that replaces it.
    started: f64,
    /// The previous scan's matches, so this one's new arrivals can be marked.
    previous_matches: Option<HashSet<String>>,
    custom_text: String,
    open_chart: Option<InstrumentId>,
    search_requested: bool,
    exporting: Option<Pending<Result<bool, String>>>,
    notice: Option<(String, bool)>,
    panel: Option<Panel>,
}

impl ScreenerPage {
    /// The Screener tab's page, which saves its screen to `store` and opens charts.
    pub fn for_tab() -> Self {
        Self::new(true)
    }

    /// Pine Studio's page: the editor's script first, no chart tabs, nothing saved.
    pub fn for_studio() -> Self {
        let mut page = Self::new(false);
        page.config.indicator = IndicatorRef::Editor;
        page.config.filters.clear();
        page.config.sort = None;
        page
    }

    fn new(opens_charts: bool) -> Self {
        Self {
            config: ScreenConfig::default(),
            opens_charts,
            store: None,
            loading_config: None,
            saved: None,
            save_due: None,
            saving: None,
            lists_job: None,
            watchlists: Vec::new(),
            list_error: None,
            saved_source: None,
            overrides: InputValues::default(),
            schema: None,
            schema_source: String::new(),
            compiling: None,
            preparing: None,
            scan: None,
            scan_key: None,
            scan_error: None,
            scanned_at: None,
            started: f64::NEG_INFINITY,
            previous_matches: None,
            custom_text: String::new(),
            open_chart: None,
            search_requested: false,
            exporting: None,
            notice: None,
            panel: None,
        }
    }

    /// Loads the watchlists and, for the tab, the saved screen.
    pub fn open(&mut self, ctx: &egui::Context, store: SharedStore) {
        if self.opens_charts && self.store.is_none() {
            let reader = store.clone();
            self.loading_config = Some(work_queue::start(Some(ctx), move || {
                crate::lock::lock(&reader)
                    .setting::<ScreenConfig>(SETTING_KEY)
                    .map(ScreenConfig::sanitized)
            }));
            self.store = Some(store.clone());
        }
        self.list_error = None;
        self.lists_job = Some(work_queue::start(Some(ctx), move || {
            let lists = crate::lock::lock(&store)
                .documents_strict::<Watchlist>("watchlist")
                .map_err(|e| e.to_string())?;
            Ok(lists
                .iter()
                .map(|list| {
                    let parsed = engine::markets(&text::export(list)).unwrap_or_default();
                    (list.name.clone(), parsed)
                })
                .collect())
        }));
    }

    /// The symbols the screen runs over.
    pub fn markets(&self) -> Vec<InstrumentId> {
        match &self.config.list {
            ListRef::Universe { id, source } => {
                universe::find(id).map_or_else(Vec::new, |u| u.markets(*source))
            }
            ListRef::Watchlist(name) => self
                .watchlists
                .iter()
                .find(|(n, _)| n == name)
                .map_or_else(Vec::new, |(_, ids)| ids.clone()),
            ListRef::Custom => self.config.custom.clone(),
        }
    }

    /// Adds a symbol picked in the search to the custom list, switching to it. The list starts
    /// from what was being screened, so a pick extends it.
    pub fn add_stock(&mut self, id: InstrumentId) {
        if !matches!(self.config.list, ListRef::Custom) {
            self.config.custom = self.markets();
            self.config.list = ListRef::Custom;
        }
        if !self.config.custom.iter().any(|m| m.key() == id.key()) {
            self.config.custom.push(id);
        }
    }

    /// A row asked for its chart; the tab opens it.
    pub fn chart_request(&mut self) -> Option<InstrumentId> {
        self.open_chart.take()
    }

    /// The page asked for the symbol search; the tab opens it.
    pub fn search_request(&mut self) -> bool {
        std::mem::take(&mut self.search_requested)
    }

    fn busy(&self) -> bool {
        self.preparing.is_some() || self.scan.as_ref().is_some_and(Scan::busy)
    }

    /// The indicator's name and source; `None` while a saved script's source is unknown.
    fn indicator(&self, editor: Option<&EditorScript>) -> Option<(String, String)> {
        match &self.config.indicator {
            IndicatorRef::Preset(id) => {
                preset::find(id).map(|p| (p.name.to_owned(), p.source.to_owned()))
            }
            IndicatorRef::Bundled(id) => {
                bundled::find(id).map(|b| (b.name.to_owned(), b.source.to_owned()))
            }
            IndicatorRef::Saved { id, name } => self
                .saved_source
                .as_ref()
                .filter(|(saved, source)| saved == id && !source.is_empty())
                .map(|(_, source)| (name.clone(), source.clone())),
            IndicatorRef::Editor => editor.map(|e| (e.name.to_owned(), e.source.to_owned())),
        }
    }

    fn indicator_label(&self, editor: Option<&EditorScript>) -> String {
        match &self.config.indicator {
            IndicatorRef::Saved { name, .. } => name.clone(),
            IndicatorRef::Editor => {
                editor.map_or("Editor".into(), |e| format!("Editor · {}", e.name))
            }
            _ => self.indicator(editor).map(|(n, _)| n).unwrap_or_default(),
        }
    }

    fn inputs<'a>(&'a self, editor: Option<&'a EditorScript>) -> &'a InputValues {
        match (&self.config.indicator, editor) {
            (IndicatorRef::Editor, Some(editor)) => editor.inputs,
            _ => &self.overrides,
        }
    }

    fn outputs(&self) -> &[Output] {
        match &self.schema {
            Some(Ok(schema)) => &schema.outputs,
            _ => &[],
        }
    }

    /// The output columns the table shows.
    fn shown_outputs(&self) -> Vec<&Output> {
        self.outputs()
            .iter()
            .enumerate()
            .filter(|(i, o)| {
                let default = !o.hidden && *i < DEFAULT_COLUMNS;
                default != self.config.toggled_columns.contains(&o.title)
            })
            .map(|(_, o)| o)
            .collect()
    }

    fn current_key(&self, editor: Option<&EditorScript>) -> Option<ScanKey> {
        let (_, source) = self.indicator(editor)?;
        Some(ScanKey {
            source,
            inputs: self.inputs(editor).clone(),
            timeframe: self.config.timeframe,
            depth: self.config.depth,
            markets: self.markets().iter().map(InstrumentId::key).collect(),
        })
    }

    /// Whether the results were scanned with settings other than the page's.
    fn stale(&self, editor: Option<&EditorScript>) -> bool {
        self.scan.is_some() && self.scan_key != self.current_key(editor)
    }

    /// Draws the page into `ui`'s whole rectangle.
    pub fn show(&mut self, ui: &mut Ui, editor: Option<EditorScript>) {
        let editor = editor.as_ref();
        self.poll(ui.ctx(), editor);
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, theme::background());

        let bar_rect = egui::Rect::from_min_size(full.min, vec2(full.width(), kit::bar::HEIGHT));
        let changes = ui
            .scope_builder(UiBuilder::new().max_rect(bar_rect), |ui| {
                toolbar::show(ui, self, editor)
            })
            .inner;
        ui.painter().hline(
            full.x_range(),
            bar_rect.bottom(),
            egui::Stroke::new(1.0, theme::separator()),
        );
        for change in changes {
            self.apply(ui.ctx(), change, editor);
        }

        let body =
            egui::Rect::from_min_max(egui::pos2(full.left(), bar_rect.bottom() + 1.0), full.max);
        ui.scope_builder(
            UiBuilder::new().max_rect(body.shrink2(vec2(16.0, 0.0))),
            |ui| {
                ui.add_space(12.0);
                if filters::strip(ui, self, editor) {
                    self.start(ui.ctx(), editor);
                }
                ui.add_space(10.0);
                summary::show(ui, self, editor);
                ui.add_space(8.0);
                table::show(ui, self);
            },
        );

        let scan_key =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        if scan_key && !self.busy() {
            self.start(ui.ctx(), editor);
        }
        self.tick_save(ui.ctx());
    }

    fn poll(&mut self, ctx: &egui::Context, editor: Option<&EditorScript>) {
        if let Some(loaded) = self
            .loading_config
            .as_mut()
            .and_then(|j| j.poll_or(|| None))
        {
            self.loading_config = None;
            if let Some(config) = loaded {
                self.saved = Some(config.clone());
                self.config = config;
            }
        }
        if let Some(result) = self
            .lists_job
            .as_mut()
            .and_then(|j| j.poll_or(|| Err("Watchlists could not be loaded.".into())))
        {
            self.lists_job = None;
            match result {
                Ok(lists) => self.watchlists = lists,
                Err(err) => self.list_error = Some(err),
            }
        }
        if let IndicatorRef::Saved { id, name } = &self.config.indicator
            && self
                .saved_source
                .as_ref()
                .is_none_or(|(saved, _)| saved != id)
        {
            let scripts = crate::ui::pine::script_catalog::scripts(ctx);
            let source = scripts.iter().find(|s| s.id.as_str() == id);
            if source.is_none() {
                self.schema = Some(Err(format!(
                    "“{name}” is no longer among your saved scripts. Choose another indicator."
                )));
                self.schema_source.clear();
            }
            // An empty source marks the script as missing, so the list is not read again.
            self.saved_source = Some((
                id.clone(),
                source.map(|s| s.source.clone()).unwrap_or_default(),
            ));
        }
        if let Some((_, source)) = self.indicator(editor)
            && source != self.schema_source
        {
            self.schema_source.clone_from(&source);
            self.schema = None;
            self.compiling = Some(work_queue::start(Some(ctx), move || {
                let indicator = Indicator::compile(&source, Default::default())?;
                Ok(Schema {
                    outputs: indicator
                        .columns
                        .iter()
                        .map(|c| Output {
                            title: c.title.clone(),
                            kind: c.kind,
                            hidden: c.hidden,
                        })
                        .collect(),
                    inputs: indicator.input_schema().clone(),
                })
            }));
        }
        if let Some(schema) = self
            .compiling
            .as_mut()
            .and_then(|j| j.poll_or(|| Err("The Pine compiler stopped.".into())))
        {
            self.compiling = None;
            if let Ok(schema) = &schema {
                self.overrides = inputs::prune_values(&self.overrides, &schema.inputs);
            }
            self.schema = Some(schema);
        }
        if let Some(result) = self
            .preparing
            .as_mut()
            .and_then(|j| j.poll_or(|| Err("The Pine compiler stopped.".into())))
        {
            self.preparing = None;
            match result {
                Ok(scan) => self.scan = Some(scan),
                Err(err) => self.scan_error = Some(err),
            }
        }
        if let Some(scan) = &mut self.scan {
            scan.poll(ctx);
        }
        if let Some(result) = self
            .exporting
            .as_mut()
            .and_then(|j| j.poll_or(|| Err("The export stopped.".into())))
        {
            self.exporting = None;
            self.notice = match result {
                Ok(true) => Some(("Results exported.".into(), false)),
                Ok(false) => None,
                Err(err) => Some((err, true)),
            };
        }
    }

    fn start(&mut self, ctx: &egui::Context, editor: Option<&EditorScript>) {
        let Some(key) = self.current_key(editor) else {
            return;
        };
        if let Some(scan) = &mut self.scan {
            scan.cancel();
        }
        // New arrivals are marked only against a finished scan of the same screen.
        self.previous_matches = self
            .scan
            .as_ref()
            .filter(|scan| !scan.busy())
            .filter(|_| {
                self.scan_key
                    .as_ref()
                    .is_some_and(|k| k.source == key.source)
            })
            .map(|scan| self.match_keys(scan));
        self.scan = None;
        self.scan_error = None;
        self.notice = None;
        let markets = self.markets();
        if markets.is_empty() {
            self.scan_error = Some("Add symbols to screen first.".into());
            return;
        }
        let settings = Settings {
            timeframe: self.config.timeframe,
            depth: self.config.depth,
            cutoff: crate::service::now_ms(),
        };
        self.scanned_at = Some(settings.cutoff);
        self.started = ctx.input(|i| i.time);
        let source = key.source.clone();
        let inputs = key.inputs.clone();
        self.scan_key = Some(key);
        self.preparing = Some(work_queue::start(Some(ctx), move || {
            Ok(Scan::new(
                Indicator::compile(&source, inputs)?,
                settings,
                markets,
            ))
        }));
    }

    /// Opens `panel`, or closes it when it is the one open.
    fn toggle_panel(&mut self, panel: Panel) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
    }

    /// Cancel ignores clicks this soon after a scan starts.
    const CANCEL_GRACE: f64 = 0.6;

    fn cancel_ready(&self, now: f64) -> bool {
        now - self.started >= Self::CANCEL_GRACE
    }

    fn cancel(&mut self) {
        self.preparing = None;
        if let Some(scan) = &mut self.scan {
            scan.cancel();
        }
    }

    fn match_keys(&self, scan: &Scan) -> HashSet<String> {
        scan.rows
            .iter()
            .filter(|(_, r)| r.as_ref().is_ok_and(|o| self.passes(scan, o) == Some(true)))
            .map(|(id, _)| id.key())
            .collect()
    }

    /// Whether a row passes every filter, as `filter::evaluate` decides.
    fn passes(&self, scan: &Scan, observation: &engine::Observation) -> Option<bool> {
        filter::evaluate(&self.config.filters, &|title| {
            lookup(scan, observation, title)
        })
    }

    fn apply(&mut self, ctx: &egui::Context, change: Change, editor: Option<&EditorScript>) {
        // A new screen brings its own filters: an open filter editor would point at another one.
        if matches!(change, Change::Preset(_) | Change::Indicator(..)) {
            self.panel = None;
        }
        match change {
            Change::List(list) => self.config.list = list,
            Change::EditCustom(text) => {
                self.config.custom = engine::markets(&text).unwrap_or_default();
                self.config.list = ListRef::Custom;
            }
            Change::Search => self.search_requested = true,
            Change::Preset(id) => {
                if let Some(preset) = preset::find(id) {
                    self.config.apply_preset(preset);
                    self.overrides.clear();
                }
            }
            Change::Indicator(indicator, source) => {
                if let (IndicatorRef::Saved { id, .. }, Some(source)) = (&indicator, source) {
                    self.saved_source = Some((id.clone(), source));
                }
                self.config.use_indicator(indicator);
                self.overrides.clear();
            }
            Change::Timeframe(timeframe) => self.config.timeframe = timeframe,
            Change::Depth(depth) => self.config.depth = depth,
            Change::Input(edit) => {
                if let Some(Ok(schema)) = &self.schema {
                    inputs::apply_edit(&mut self.overrides, &schema.inputs, edit);
                }
            }
            Change::ResetInputs => self.overrides.clear(),
            Change::ToggleColumn(title) => {
                let toggled = &mut self.config.toggled_columns;
                if let Some(i) = toggled.iter().position(|t| *t == title) {
                    toggled.remove(i);
                } else {
                    toggled.push(title);
                }
            }
            Change::Export => self.export(ctx, editor),
        }
    }

    fn export(&mut self, ctx: &egui::Context, editor: Option<&EditorScript>) {
        let Some(scan) = &self.scan else {
            return;
        };
        let (header, rows) = table::export_rows(self, scan);
        let csv = crate::model::screener::export::csv(&header, &rows);
        let date = crate::format::iso8601(crate::service::now_ms());
        let name = crate::model::screener::export::file_name(
            &self.indicator_label(editor),
            &self.config.timeframe.label(),
            &date[..10],
        );
        self.exporting = Some(work_queue::SNAPSHOTS.start(Some(ctx), move || {
            use crate::service::system::file_dialog;
            let path = file_dialog::choose_save_path("Export screen results", &name)?;
            path.map(|path| file_dialog::write_text(&path, &csv))
                .transpose()
                .map(|written| written.is_some())
        }));
    }

    /// Saves the tab's screen a moment after it last changed.
    fn tick_save(&mut self, ctx: &egui::Context) {
        let Some(store) = &self.store else {
            return;
        };
        if self.loading_config.is_some() {
            return;
        }
        if let Some(job) = &mut self.saving
            && job.poll_or(|| ()).is_some()
        {
            self.saving = None;
        }
        if self.saved.as_ref() == Some(&self.config) {
            self.save_due = None;
            return;
        }
        let due = *self
            .save_due
            .get_or_insert_with(|| Instant::now() + SAVE_DELAY);
        if Instant::now() < due {
            ctx.request_repaint_after(due - Instant::now());
            return;
        }
        if self.saving.is_some() {
            return;
        }
        let config = self.config.clone();
        let store = store.clone();
        self.saved = Some(config.clone());
        self.save_due = None;
        self.saving = Some(work_queue::start(None, move || {
            // A preference: a failed write leaves the previous screen saved.
            let _ = crate::lock::lock(&store).set_setting(SETTING_KEY, &config);
        }));
    }
}

/// What the bar and its menus change.
pub(crate) enum Change {
    List(ListRef),
    EditCustom(String),
    Search,
    Preset(&'static str),
    /// The indicator and, for a saved script, its source.
    Indicator(IndicatorRef, Option<String>),
    Timeframe(Timeframe),
    Depth(usize),
    Input(InputEdit),
    ResetInputs,
    ToggleColumn(String),
    Export,
}

/// An output's two values in a row, by title.
fn lookup(scan: &Scan, observation: &engine::Observation, title: &str) -> Option<Pair> {
    let index = scan
        .indicator
        .columns
        .iter()
        .position(|c| c.title == title)?;
    observation.values.get(index).copied()
}

/// The sort key's value in a row, for ranking.
fn sort_value(scan: &Scan, observation: &engine::Observation, key: &SortKey) -> Option<f64> {
    let snapshot = &observation.snapshot;
    match key {
        SortKey::Symbol => None,
        SortKey::Price => Some(snapshot.close),
        SortKey::Change => snapshot.change,
        SortKey::Volume => Some(snapshot.volume),
        SortKey::RelativeVolume => snapshot.relative_volume,
        SortKey::Output(title) => lookup(scan, observation, title).and_then(|[_, v]| v),
    }
}

/// A sensible new filter on `output`: true for a condition, above zero for a value.
fn default_filter(output: &Output) -> Filter {
    use crate::model::screener::filter::{Operand, Operator};
    if output.kind.is_boolean() {
        Filter::new(&output.title, Operator::IsTrue, Operand::default())
    } else {
        Filter::new(&output.title, Operator::Greater, Operand::Value(0.0))
    }
}
