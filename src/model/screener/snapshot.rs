//! The market columns every screen shows beside its indicator's outputs, read from the same closed
//! bars the script ran on: the latest close, its change from the close before, the bar's volume
//! against its recent average, and a short trail of closes for the row's sparkline.

use crate::model::Kline;

/// Bars the sparkline covers.
pub const TRAIL: usize = 40;
/// Bars before the latest that its relative volume is measured against.
pub const VOLUME_AVERAGE: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub close: f64,
    /// Percent change of the latest close from the previous close.
    pub change: Option<f64>,
    pub volume: f64,
    /// The latest volume over the mean of the [`VOLUME_AVERAGE`] bars before it.
    pub relative_volume: Option<f64>,
    pub trail: Vec<f32>,
}

impl Snapshot {
    /// `None` without a bar. `bars` are chronological and all closed.
    pub fn from_bars(bars: &[Kline]) -> Option<Self> {
        let last = bars.last()?;
        let previous = bars.len().checked_sub(2).map(|i| &bars[i]);
        let change = previous
            .filter(|p| p.close != 0.0)
            .map(|p| (last.close / p.close - 1.0) * 100.0)
            .filter(|c| c.is_finite());
        let before = &bars[..bars.len() - 1];
        let window = &before[before.len().saturating_sub(VOLUME_AVERAGE)..];
        let relative_volume = (window.len() == VOLUME_AVERAGE)
            .then(|| window.iter().map(|b| b.volume).sum::<f64>() / VOLUME_AVERAGE as f64)
            .filter(|mean| *mean > 0.0)
            .map(|mean| last.volume / mean);
        Some(Self {
            close: last.close,
            change,
            volume: last.volume,
            relative_volume,
            trail: bars[bars.len().saturating_sub(TRAIL)..]
                .iter()
                .map(|b| b.close as f32)
                .collect(),
        })
    }
}

/// Volume written short: `950`, `12.4K`, `3.21M`, `1.05B`.
pub fn compact_volume(volume: f64) -> String {
    let magnitude = volume.abs();
    let (scaled, suffix) = if magnitude >= 1e12 {
        (volume / 1e12, "T")
    } else if magnitude >= 1e9 {
        (volume / 1e9, "B")
    } else if magnitude >= 1e6 {
        (volume / 1e6, "M")
    } else if magnitude >= 1e3 {
        (volume / 1e3, "K")
    } else {
        return format!("{volume:.0}");
    };
    if scaled.abs() >= 100.0 {
        format!("{scaled:.0}{suffix}")
    } else if scaled.abs() >= 10.0 {
        format!("{scaled:.1}{suffix}")
    } else {
        format!("{scaled:.2}{suffix}")
    }
}

/// A price as a screener row shows it: two decimals from 1 up, grouped from 1,000, and for a
/// price under 1 as many decimals as it needs (at least four): `0.6003`, `0.00000367`.
pub fn price_text(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude >= 1.0 {
        return if magnitude >= 1_000.0 {
            crate::format::price(value)
        } else {
            format!("{value:.2}")
        };
    }
    fine(value, 4)
}

/// An indicator value: whole numbers bare, two decimals from 0.1 up, and four significant
/// digits below that, so a small reading never rounds to `0.0000`. Never `-0`.
pub fn value_text(value: f64) -> String {
    let text = if value == value.trunc() && value.abs() < 1e9 {
        format!("{value:.0}")
    } else if value.abs() >= 0.1 {
        format!("{value:.2}")
    } else {
        fine(value, 4)
    };
    if text
        .trim_start_matches('-')
        .bytes()
        .all(|b| b == b'0' || b == b'.')
    {
        text.trim_start_matches('-').to_owned()
    } else {
        text
    }
}

/// A number under 1 to four significant digits (up to ten decimals), trailing
/// zeros trimmed down to `min_decimals`.
fn fine(value: f64, min_decimals: usize) -> String {
    let magnitude = value.abs();
    let leading = if magnitude > 0.0 {
        (-magnitude.log10().floor()) as usize
    } else {
        0
    };
    let decimals = (leading + 3).clamp(min_decimals, 10);
    let text = format!("{value:.decimals$}");
    let point = text.find('.').map_or(text.len(), |i| i + 1);
    let keep = text.trim_end_matches('0').len().max(point + min_decimals);
    text[..keep.min(text.len())].to_owned()
}

/// A change written with its sign: `+2.35%`, `−0.80%`, `0.00%`.
pub fn signed_percent(change: f64) -> String {
    if change.abs() < 0.005 {
        "0.00%".into()
    } else if change > 0.0 {
        format!("+{change:.2}%")
    } else {
        format!("−{:.2}%", change.abs())
    }
}
