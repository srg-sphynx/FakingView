//! What a screen is made of, as the Screener tab saves it between launches: the symbols, the
//! indicator, the timeframe, the filters and how results are ranked and shown. Indicator inputs
//! are not kept, as on TradingView: a screen starts from the script's defaults.

use super::filter::Filter;
use super::{preset, universe};
use crate::model::{DataSource, InstrumentId, Timeframe};
use serde::{Deserialize, Serialize};

/// The setting the Screener tab's screen is saved under. Local to this Mac.
pub const SETTING_KEY: &str = "screener.screen";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum IndicatorRef {
    /// A ready-made screen (`preset::ALL`).
    Preset(String),
    /// An indicator bundled with the app (`model::pine::bundled`).
    Bundled(String),
    /// A saved script, by id; the name is kept for the label while the script list loads.
    Saved { id: String, name: String },
    /// The Pine Studio editor's current text. Never saved.
    Editor,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum ListRef {
    /// A built-in list (`universe::ALL`) on one provider.
    Universe { id: String, source: DataSource },
    /// A saved watchlist, by name.
    Watchlist(String),
    /// Symbols the user picked or typed.
    Custom,
}

/// What the results are ranked by.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum SortKey {
    Symbol,
    Price,
    Change,
    Volume,
    RelativeVolume,
    /// An indicator output, by title.
    Output(String),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct ScreenConfig {
    pub list: ListRef,
    pub custom: Vec<InstrumentId>,
    pub indicator: IndicatorRef,
    pub timeframe: Timeframe,
    pub depth: usize,
    pub filters: Vec<Filter>,
    /// The key and whether highest first.
    pub sort: Option<(SortKey, bool)>,
    /// Output columns the user turned off (or, for a hidden plot, on).
    pub toggled_columns: Vec<String>,
    /// Rows that fail the filters are listed too.
    pub show_all: bool,
}

impl Default for ScreenConfig {
    fn default() -> Self {
        let mut config = Self {
            list: ListRef::Universe {
                id: universe::ALL[0].id.into(),
                source: universe::ALL[0].sources()[0],
            },
            custom: Vec::new(),
            indicator: IndicatorRef::Preset(preset::DEFAULT.into()),
            timeframe: Timeframe::DAY_1,
            depth: 300,
            filters: Vec::new(),
            sort: None,
            toggled_columns: Vec::new(),
            show_all: false,
        };
        if let Some(preset) = preset::find(preset::DEFAULT) {
            config.apply_preset(preset);
        }
        config
    }
}

/// History length a scan may ask for.
pub const DEPTH_RANGE: std::ops::RangeInclusive<usize> = 50..=5_000;

impl ScreenConfig {
    /// Takes on a ready-made screen: its indicator, bars, filters and ranking. The symbols stay.
    pub fn apply_preset(&mut self, preset: &preset::Preset) {
        self.indicator = IndicatorRef::Preset(preset.id.into());
        self.timeframe = preset.timeframe;
        self.depth = preset.depth;
        self.filters = (preset.filters)();
        self.sort = preset
            .sort
            .map(|(title, descending)| (SortKey::Output(title.into()), descending));
        self.toggled_columns.clear();
    }

    /// Takes on another indicator with no filters, as a new screen.
    pub fn use_indicator(&mut self, indicator: IndicatorRef) {
        self.indicator = indicator;
        self.filters.clear();
        self.toggled_columns.clear();
        self.sort = None;
        self.depth = self.depth.max(300);
    }

    /// A saved screen made sane: a history length in range and a list that still exists.
    pub fn sanitized(mut self) -> Self {
        self.depth = self.depth.clamp(*DEPTH_RANGE.start(), *DEPTH_RANGE.end());
        if let ListRef::Universe { id, .. } = &self.list
            && universe::find(id).is_none()
        {
            self.list = Self::default().list;
        }
        if matches!(self.indicator, IndicatorRef::Editor) {
            self.indicator = Self::default().indicator;
        }
        self
    }
}
