use super::{Indicator, Row, Settings};
use crate::model::{
    InstrumentId,
    watchlist::text::{self, Row as ImportRow},
};
use crate::service::{
    self,
    work_queue::{self, Pending},
};
use eframe::egui;
use std::collections::{HashSet, VecDeque};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Parse using the same exchange and ticker rules as watchlist import. Refuse incomplete lists.
pub fn markets(input: &str) -> Result<Vec<InstrumentId>, String> {
    let parsed = text::parse(input);
    if parsed.truncated {
        return Err("The symbol list exceeds the watchlist import limit.".into());
    }
    if let Some(s) = parsed.skipped.first() {
        return Err(format!("Item {} ({}): {}", s.line, s.text, s.reason));
    }
    let mut seen = HashSet::new();
    let ids: Vec<_> = parsed
        .rows
        .into_iter()
        .filter_map(|r| match r {
            ImportRow::Instrument(i) if seen.insert(i.instrument.key()) => Some(i.instrument),
            _ => None,
        })
        .collect();
    if ids.is_empty() {
        return Err("Enter at least one exchange-qualified symbol.".into());
    }
    Ok(ids)
}

type Job = (InstrumentId, Pending<Result<super::Observation, String>>);

/// Symbols fetched and evaluated at once. Each provider's own lane in the work queue still paces
/// its requests.
const WORKERS: usize = 4;

pub struct Scan {
    pub indicator: Arc<Indicator>,
    pub settings: Settings,
    pub total: usize,
    pub rows: Vec<Row>,
    waiting: VecDeque<InstrumentId>,
    active: Vec<Job>,
    cancelled: Arc<AtomicBool>,
}

impl Scan {
    pub fn new(indicator: Indicator, settings: Settings, markets: Vec<InstrumentId>) -> Self {
        Self {
            indicator: Arc::new(indicator),
            settings,
            total: markets.len(),
            rows: Vec::new(),
            waiting: markets.into(),
            active: Vec::new(),
            cancelled: Arc::default(),
        }
    }

    /// Symbols with a result, out of [`Self::total`].
    pub fn done(&self) -> usize {
        self.rows.len()
    }

    pub fn busy(&self) -> bool {
        !self.waiting.is_empty() || !self.active.is_empty()
    }

    pub fn cancel(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.waiting.clear();
        self.active.clear();
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.poll_with(ctx, |market, settings| {
            let (timeframe, depth, now) = (settings.timeframe, settings.depth, settings.cutoff);
            if let Some(bars) = super::bars::get(market, timeframe, depth, now) {
                return Ok(bars);
            }
            let bars = service::fetch_klines_range(
                market.source,
                &market.api_symbol(),
                timeframe,
                0,
                now,
                depth + 1,
            )
            .map_err(|e| e.to_string())?;
            super::bars::put(market, timeframe, depth, now, &bars);
            Ok(bars)
        });
    }

    pub(super) fn poll_with(
        &mut self,
        ctx: &egui::Context,
        fetch: fn(&InstrumentId, Settings) -> Result<Vec<crate::model::Kline>, String>,
    ) {
        self.active.retain_mut(|(id, job)| {
            let Some(value) = job.poll_or(|| Err("Screening worker stopped.".into())) else {
                return true;
            };
            self.rows.push((id.clone(), value));
            false
        });
        // Bound queued work as well as workers, so cancel/re-scan never leaves a whole
        // watchlist in front of another chart in a provider's rate-limited lane.
        while self.active.len() < WORKERS {
            let Some(id) = self.waiting.pop_front() else {
                break;
            };
            let market = id.clone();
            let indicator = self.indicator.clone();
            let settings = self.settings;
            let cancel = self.cancelled.clone();
            let job = work_queue::start_for(id.source, Some(ctx), move || {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelled".into());
                }
                if !market.source.takes_indicators() {
                    return Err(format!(
                        "{} quotes a line with no candles to screen.",
                        market.source.display_name()
                    ));
                }
                let bars = fetch(&market, settings)?;
                indicator.evaluate(&market, &bars, settings, cancel)
            });
            self.active.push((id, job));
        }
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel();
    }
}
