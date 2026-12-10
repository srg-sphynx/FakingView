//! Bars a scan fetched, kept for a few minutes so trying another screen or rescanning the same
//! list does not fetch every symbol again: a rate-limited provider answers one symbol at a time.
//! Bars are reused only while no new bar of their timeframe can have closed since the fetch.

use crate::model::{InstrumentId, Kline, Timeframe};
use std::collections::HashMap;
use std::sync::Mutex;

/// How long fetched bars are reused at most.
const TTL_MS: i64 = 5 * 60_000;
/// Series kept at once; the oldest go first.
const CAPACITY: usize = 512;

struct Entry {
    fetched_at: i64,
    /// The history length asked for; a request for less is served from it.
    depth: usize,
    bars: Vec<Kline>,
}

static HELD: Mutex<Option<HashMap<(String, Timeframe), Entry>>> = Mutex::new(None);

/// `id`'s last `depth + 1` bars on `timeframe` as of `now`, fetched within the last few minutes,
/// if they are held and no bar can have closed since.
pub(super) fn get(
    id: &InstrumentId,
    timeframe: Timeframe,
    depth: usize,
    now: i64,
) -> Option<Vec<Kline>> {
    let held = HELD.lock().ok()?;
    let entry = held.as_ref()?.get(&(id.key(), timeframe))?;
    if entry.depth < depth || !fresh(entry.fetched_at, now, timeframe) {
        return None;
    }
    let skip = entry.bars.len().saturating_sub(depth + 1);
    Some(entry.bars[skip..].to_vec())
}

/// Keeps `bars`, fetched at `now` for a request of `depth` bars.
pub(super) fn put(id: &InstrumentId, timeframe: Timeframe, depth: usize, now: i64, bars: &[Kline]) {
    let Ok(mut held) = HELD.lock() else {
        return;
    };
    let held = held.get_or_insert_with(HashMap::new);
    held.retain(|(_, tf), entry| fresh(entry.fetched_at, now, *tf));
    if held.len() >= CAPACITY
        && let Some(oldest) = held
            .iter()
            .min_by_key(|(_, e)| e.fetched_at)
            .map(|(k, _)| k.clone())
    {
        held.remove(&oldest);
    }
    held.insert(
        (id.key(), timeframe),
        Entry {
            fetched_at: now,
            depth,
            bars: bars.to_vec(),
        },
    );
}

/// Whether bars fetched at `fetched_at` still hold every bar closed by `now`: within the TTL and
/// in the same period of the timeframe, so no bar has closed in between.
fn fresh(fetched_at: i64, now: i64, timeframe: Timeframe) -> bool {
    let period = timeframe.nominal_ms().max(1);
    now >= fetched_at && now - fetched_at < TTL_MS && now / period == fetched_at / period
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DataSource;

    fn bars(n: i64) -> Vec<Kline> {
        (0..n)
            .map(|i| Kline {
                open_time: i * 60_000,
                close_time: (i + 1) * 60_000 - 1,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: i as f64,
                volume: 1.0,
            })
            .collect()
    }

    #[test]
    fn bars_are_reused_for_shorter_requests_until_a_bar_can_have_closed() {
        let id = InstrumentId::new(DataSource::Binance, "ZZTESTUSDT");
        let day = Timeframe::DAY_1;
        let noon = 20_000 * 86_400_000 + 43_200_000;
        put(&id, day, 300, noon, &bars(301));
        let got = get(&id, day, 200, noon + 60_000).expect("held");
        assert_eq!(got.len(), 201);
        assert_eq!(got.last().unwrap().close, 300.0);
        assert!(
            get(&id, day, 500, noon + 60_000).is_none(),
            "longer history"
        );
        assert!(get(&id, day, 200, noon + TTL_MS).is_none(), "too old");
        let late = 20_001 * 86_400_000 - 60_000;
        put(&id, day, 300, late, &bars(301));
        assert!(
            get(&id, day, 300, late + 120_000).is_none(),
            "a daily bar closed"
        );
        assert!(
            get(&id, Timeframe::HOUR_1, 300, late).is_none(),
            "another timeframe"
        );
    }
}
