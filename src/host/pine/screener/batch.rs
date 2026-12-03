use super::{Indicator, Row, Settings};
use crate::model::{
    DataSource, InstrumentId,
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
            service::fetch_klines_range(
                market.source,
                &market.api_symbol(),
                settings.timeframe,
                0,
                settings.cutoff,
                settings.depth + 1,
            )
            .map_err(|e| e.to_string())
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
        while self.active.len() < 3 {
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
                if !(market.source.is_indian_market() || market.source == DataSource::Alpaca) {
                    return Err("Choose an Indian market or a US stock on Alpaca.".into());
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
