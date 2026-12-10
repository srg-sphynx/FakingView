//! Ready-made screens: an indicator written for screening, the bars it needs and the filters and
//! ranking that turn its outputs into a list of setups. Each is a starting point the user can
//! change: its filters, inputs and timeframe are edited like any other screen's.

use super::filter::{Filter, Operand, Operator};
use crate::model::Timeframe;

pub struct Preset {
    /// Stable: saved with the screen. Never reuse or rename one.
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub source: &'static str,
    pub timeframe: Timeframe,
    /// Closed bars each symbol is evaluated over.
    pub depth: usize,
    pub filters: fn() -> Vec<Filter>,
    /// The output the results are ranked by, and whether highest first.
    pub sort: Option<(&'static str, bool)>,
}

pub fn find(id: &str) -> Option<&'static Preset> {
    ALL.iter().find(|preset| preset.id == id)
}

/// The screen a new Screener tab opens on.
pub const DEFAULT: &str = "breakout-score";

pub static ALL: [Preset; 8] = [
    Preset {
        id: "breakout-score",
        name: "Breakout score",
        category: "Breakouts",
        summary: "Ranks setups 0–100 on trend, nearness to the yearly high, volume, momentum and tightening volatility.",
        source: include_str!("presets/breakout-score.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 320,
        filters: || {
            vec![Filter::new(
                "Score",
                Operator::GreaterOrEqual,
                Operand::Value(60.0),
            )]
        },
        sort: Some(("Score", true)),
    },
    Preset {
        id: "range-breakout",
        name: "Range breakout",
        category: "Breakouts",
        summary: "Closes above the highest high of the prior 20 bars, a Donchian channel breakout.",
        source: include_str!("presets/range-breakout.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 120,
        filters: || {
            vec![Filter::new(
                "Upside breakout",
                Operator::IsTrue,
                Operand::default(),
            )]
        },
        sort: Some(("Above high %", true)),
    },
    Preset {
        id: "volume-breakout",
        name: "Volume breakout",
        category: "Breakouts",
        summary: "A close above the 20-bar high on at least twice the average volume.",
        source: include_str!("presets/volume-breakout.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 120,
        filters: || {
            vec![Filter::new(
                "Breakout on volume",
                Operator::IsTrue,
                Operand::default(),
            )]
        },
        sort: Some(("Relative volume", true)),
    },
    Preset {
        id: "high-52-week",
        name: "Near 52-week high",
        category: "Breakouts",
        summary: "Within 5% of the highest high of the past year, where leaders tend to set up.",
        source: include_str!("presets/high-52-week.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 300,
        filters: || {
            vec![Filter::new(
                "Near 52-week high",
                Operator::IsTrue,
                Operand::default(),
            )]
        },
        sort: Some(("From high %", true)),
    },
    Preset {
        id: "volatility-squeeze",
        name: "Volatility squeeze",
        category: "Breakouts",
        summary: "Bollinger Bands inside the Keltner Channel: a coiled range that often precedes an expansion.",
        source: include_str!("presets/volatility-squeeze.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 200,
        filters: || {
            vec![Filter::new(
                "In squeeze",
                Operator::IsTrue,
                Operand::default(),
            )]
        },
        sort: Some(("Squeeze bars", true)),
    },
    Preset {
        id: "stage-two-uptrend",
        name: "Stage 2 uptrend",
        category: "Trend",
        summary: "The trend template: price over rising 50, 150 and 200-bar averages, 30% off the low and within 25% of the high.",
        source: include_str!("presets/stage-two-uptrend.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 320,
        filters: || {
            vec![Filter::new(
                "Trend template",
                Operator::IsTrue,
                Operand::default(),
            )]
        },
        sort: Some(("From high %", true)),
    },
    Preset {
        id: "moving-average-cross",
        name: "Fresh golden cross",
        category: "Trend",
        summary: "The 50 EMA above the 200 EMA by less than 3%: a recent cross that has not run away yet.",
        source: include_str!("presets/moving-average-cross.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 500,
        filters: || {
            vec![
                Filter::new(
                    "Fast EMA",
                    Operator::Greater,
                    Operand::Output("Slow EMA".into()),
                ),
                Filter::new("Spread %", Operator::Less, Operand::Value(3.0)),
            ]
        },
        sort: Some(("Spread %", false)),
    },
    Preset {
        id: "rsi-momentum",
        name: "RSI momentum",
        category: "Momentum",
        summary: "RSI between 60 and 80: strong momentum that is not yet overbought.",
        source: include_str!("presets/rsi-momentum.pine"),
        timeframe: Timeframe::DAY_1,
        depth: 200,
        filters: || vec![Filter::range("RSI", Operator::WithinRange, 60.0, 80.0)],
        sort: Some(("RSI", true)),
    },
];
