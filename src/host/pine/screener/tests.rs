use super::*;
use crate::model::DataSource;
use crate::service::market::{india, kite};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

// NSE equity bhavcopy, EQ series, 18–25 June 2024. Source CSVs are linked in docs/pine-screener.md.
// Adapt those exchange records to the three documented wire formats, then run the real parsers.
fn history(id: &InstrumentId, settings: Settings) -> Result<Vec<Kline>, String> {
    let ticker = id.symbol.strip_prefix("NSE:").unwrap();
    let mut rows = Vec::new();
    for line in include_str!("nse_june_2024.csv").lines().skip(1) {
        let fields: Vec<_> = line.split(',').collect();
        if fields[1] != ticker {
            continue;
        }
        let (date, n) = (fields[0], |i: usize| fields[i].parse::<f64>().unwrap());
        let stamp = format!("{date}T00:00:00+05:30");
        let epoch =
            crate::format::parse_iso8601(&format!("{date}T00:00:00Z")).unwrap() / 1000 - 19800;
        rows.push(match id.source {
            DataSource::IndMoney => {
                json!({"ts":epoch,"o":n(2),"h":n(3),"l":n(4),"c":n(5),"v":n(6)})
            }
            _ => json!([stamp, n(2), n(3), n(4), n(5), n(6)]),
        });
    }
    let route = if ticker == "INFY" {
        "NSE_1594"
    } else {
        "NSE_2885"
    };
    match id.source {
        DataSource::Kite => kite::parse_history_fixture(
            &json!({"status":"success","data":{"candles": rows}}).to_string(),
            settings.timeframe,
        ),
        DataSource::Groww => india::parse_history_fixture(
            india::GROWW,
            &json!({"status":"SUCCESS","payload":{"candles":rows}}),
            ticker,
            settings.timeframe,
        ),
        DataSource::IndMoney => india::parse_history_fixture(
            india::IND_MONEY,
            &json!({"success":true,"data":{(route):{"candles":rows}}}),
            route,
            settings.timeframe,
        ),
        _ => unreachable!(),
    }
    .map_err(|e| e.to_string())
}

const SOURCE: &str = "//@version=6\nindicator(\"Equity screen\")\nn = input.int(3, \"Length\")\nm = ta.sma(close, n)\np = plot(m, \"SMA\")\nr = ta.rsi(close,n)\nplot(r, \"RSI\")\nplot(volume, \"Quantity\")\nalertcondition(r > 50, \"RSI above 50\", \"signal\")\nplot(timeframe.in_seconds(), \"Interval\")\nplot(syminfo.currency == \"INR\" ? 1 : 0, \"INR\")";
fn settings() -> Settings {
    Settings {
        timeframe: Timeframe::DAY_1,
        depth: 500,
        cutoff: crate::format::parse_iso8601("2024-06-26T00:00:00Z").unwrap(),
    }
}
fn assert_near(actual: Option<f64>, expected: f64) {
    assert!(
        (actual.unwrap() - expected).abs() < 1e-9,
        "{actual:?} != {expected}"
    );
}
fn finish(scan: &mut Scan, fetch: fn(&InstrumentId, Settings) -> Result<Vec<Kline>, String>) {
    let start = Instant::now();
    let ctx = eframe::egui::Context::default();
    while scan.busy() {
        scan.poll_with(&ctx, fetch);
        assert!(start.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn three_provider_formats_screen_two_nse_equities_against_exchange_figures() {
    let ids = markets("NSE:INFY,GROWW:NSE:INFY,INDMONEY:NSE:INFY,KITE:NSE:RELIANCE,GROWW:NSE:RELIANCE,INDMONEY:NSE:RELIANCE,KITE:NSE:INFY,KITE:NSE:MISSING").unwrap();
    let indicator = Indicator::compile(SOURCE, Default::default()).unwrap();
    let mut scan = Scan::new(indicator, settings(), ids);
    finish(&mut scan, history);
    assert_eq!(scan.rows.len(), 7);
    assert_eq!(scan.indicator.columns[3].title, "RSI above 50");
    for (id, result) in &scan.rows {
        if id.symbol == "NSE:MISSING" {
            assert!(result.is_err());
            continue;
        }
        let row = result.as_ref().unwrap();
        assert_eq!(
            (row.bars, row.bar_open),
            (6, settings().cutoff - 86_400_000)
        );
        // Independently evaluated with rational arithmetic on NSE CLOSE_PRICE:
        // SMA from three closes, Wilder RSI seeded with the first three close-to-close changes.
        let (sma, previous, rsi, volume, matched) = match id.symbol.as_str() {
            "NSE:INFY" => (
                1533.9333333333334,
                1525.0833333333333,
                89.06403940886699,
                4551525.,
                1.,
            ),
            "NSE:RELIANCE" => (
                2899.883333333333,
                2912.9166666666665,
                41.68011958146487,
                3522693.,
                0.,
            ),
            _ => unreachable!(),
        };
        assert_near(row.values[0][1], sma);
        assert_near(row.values[0][0], previous);
        assert_near(row.values[1][1], rsi);
        assert_eq!(row.values[2][1], Some(volume));
        assert_eq!(row.values[3][1], Some(matched));
        assert_eq!(row.values[4][1], Some(86400.));
        assert_eq!(row.values[5][1], Some(1.));
    }
}

#[test]
fn cutoff_excludes_forming_and_future_bars_and_fixes_interval_across_weekend() {
    let market = InstrumentId::new(DataSource::Groww, "NSE:INFY");
    let settings = Settings {
        cutoff: crate::format::parse_iso8601("2024-06-25T09:30:00Z").unwrap(),
        ..settings()
    };
    let bars = history(&market, settings).unwrap();
    let indicator = Indicator::compile(SOURCE, Default::default()).unwrap();
    let row = indicator
        .evaluate(&market, &bars, settings, Arc::default())
        .unwrap();
    assert_eq!(row.bars, 5);
    assert_near(row.values[0][1], 1525.0833333333333);
    assert_eq!(row.values[4][1], Some(86400.));
    let settings = Settings {
        depth: 1,
        ..settings
    };
    let short = indicator
        .evaluate(&market, &bars, settings, Arc::default())
        .unwrap();
    assert_eq!(short.values[0], [None, None]);
    assert_eq!(short.values[2], [None, Some(5564989.)]);
    let end = Settings {
        cutoff: bars[0].close_time,
        ..settings
    };
    assert!(
        indicator
            .evaluate(&market, &bars, end, Arc::default())
            .is_err()
    );
}

#[test]
fn inputs_duplicates_failed_compilation_and_partial_output() {
    let source = "//@version=6\nindicator(\"T\")\nn = input.int(2)\nplot(ta.sma(close,n), \"X\")\nplot(close, \"X\")";
    let default = Indicator::compile(source, HashMap::new()).unwrap();
    let id = default.program.input_schema.inputs[0].id.clone();
    let indicator = Indicator::compile(source, HashMap::from([(id, InputValue::Int(3))])).unwrap();
    let market = InstrumentId::new(DataSource::Kite, "NSE:INFY");
    let bars = history(&market, settings()).unwrap();
    let row = indicator
        .evaluate(&market, &bars, settings(), Arc::default())
        .unwrap();
    assert_near(row.values[0][1], 1533.9333333333334);
    assert_near(row.values[1][1], 1541.95);
    for bad in [
        "plot(close",
        "strategy('T')\nplot(close)",
        "indicator('T')\nplot(request.security('NASDAQ:AAPL','D',close))",
        "indicator('T')\nbgcolor(color.red)",
    ] {
        assert!(
            Indicator::compile(&format!("//@version=6\n{bad}"), Default::default()).is_err(),
            "{bad}"
        );
    }
    let broken = Indicator::compile("//@version=6\nindicator('T')\nplot(close)\nif barstate.islast\n    runtime.error('failed on last')",HashMap::new()).unwrap();
    assert!(
        broken
            .evaluate(&market, &bars, settings(), Arc::default())
            .unwrap_err()
            .contains("failed on last")
    );
}

#[test]
fn universe_validation_retains_venue_and_never_silently_drops_an_invalid_entry() {
    let ids =
        markets("###Cash\nNSE:infy\nKITE:NSE:INFY\nKITE:BSE:INFY\nGROWW:NSE:INFY\nNASDAQ:AAPL")
            .unwrap();
    assert_eq!(
        ids.iter().map(InstrumentId::key).collect::<Vec<_>>(),
        [
            "KITE:NSE:INFY",
            "KITE:BSE:INFY",
            "GROWW:NSE:INFY",
            "ALPACA:AAPL"
        ]
    );
    assert!(markets("NSE:INFY,BOGUS:TCS").is_err());
    assert!(markets("###Empty").is_err());
}

#[test]
fn cancellation_keeps_completed_rows_and_discards_unstarted_jobs() {
    let ids = markets("NSE:INFY,NSE:RELIANCE").unwrap();
    let mut scan = Scan::new(
        Indicator::compile(SOURCE, HashMap::new()).unwrap(),
        settings(),
        ids,
    );
    scan.cancel();
    finish(&mut scan, |_, _| panic!("cancelled work ran"));
    assert!(scan.rows.is_empty());
    assert_eq!(scan.total, 2);
}

#[test]
fn malformed_broker_responses_are_errors() {
    assert!(
        kite::parse_history_fixture(
            r#"{"status":"error","message":"refused"}"#,
            Timeframe::DAY_1
        )
        .is_err()
    );
    assert!(
        india::parse_history_fixture(
            india::IND_MONEY,
            &json!({"success":true,"data":{"NSE_1594":{"candles":[{"ts":1718701200}]}}}),
            "NSE_1594",
            Timeframe::DAY_1
        )
        .is_err()
    );
    assert!(
        india::parse_history_fixture(
            india::GROWW,
            &json!({"status":"SUCCESS","payload":{"candles":[Value::Null]}}),
            "NSE-INFY",
            Timeframe::DAY_1
        )
        .is_err()
    );
}

fn live_provider() -> DataSource {
    use crate::service::keychain::market_tokens::MarketToken;
    // Tests use the in-memory credential backend. These optional tokens never reach Keychain.
    let (source, token) = match std::env::var("FAKINGVIEW_SCREEN_PROVIDER").as_deref() {
        Ok("GROWW") => (DataSource::Groww, Some(MarketToken::Groww)),
        Ok("INDMONEY") => (DataSource::IndMoney, Some(MarketToken::IndMoney)),
        Ok("KITE") => (DataSource::Kite, None),
        _ => panic!("Set FAKINGVIEW_SCREEN_PROVIDER to KITE, GROWW or INDMONEY"),
    };
    if let Some(token) = token {
        token
            .save(&std::env::var("FAKINGVIEW_SCREEN_TOKEN").expect("Set FAKINGVIEW_SCREEN_TOKEN"))
            .expect("Invalid token format");
    }
    source
}

fn live_scan(source: DataSource, script: &str, settings: Settings) -> Scan {
    let symbols: Vec<_> = ["NSE:INFY", "NSE:RELIANCE"]
        .map(|s| InstrumentId::new(source, s))
        .into();
    scan_symbols(symbols, script, settings)
}

fn scan_symbols(symbols: Vec<InstrumentId>, script: &str, settings: Settings) -> Scan {
    let total = symbols.len();
    let mut scan = Scan::new(
        Indicator::compile(script, Default::default()).unwrap(),
        settings,
        symbols,
    );
    let ctx = eframe::egui::Context::default();
    let start = Instant::now();
    while scan.busy() {
        scan.poll(&ctx);
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "Provider timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(scan.rows.len(), total);
    scan
}

#[test]
#[ignore = "requires an entitled Indian market-data session and network access"]
fn live_indian_stock_screen() {
    let source = live_provider();
    let settings = Settings {
        cutoff: crate::service::now_ms(),
        depth: 32,
        timeframe: Timeframe::DAY_1,
    };
    let scan = live_scan(source, SOURCE, settings);
    for (id, result) in scan.rows.iter() {
        let row = result
            .as_ref()
            .expect("The broker must return a screen result");
        // Independent short range read checks both the selected bar and rolling-window arithmetic.
        let recent = crate::service::fetch_klines_range(
            source,
            &id.api_symbol(),
            settings.timeframe,
            0,
            settings.cutoff,
            5,
        )
        .unwrap();
        let closed: Vec<_> = recent
            .iter()
            .filter(|b| b.close_time < settings.cutoff)
            .rev()
            .take(3)
            .collect();
        assert_eq!(closed.len(), 3);
        assert_eq!(row.bar_open, closed[0].open_time);
        assert_near(
            row.values[0][1],
            closed.iter().map(|b| b.close).sum::<f64>() / 3.,
        );
        assert_near(row.values[2][1], closed[0].volume);
    }
}

#[test]
#[ignore = "requires an entitled Indian market-data session and network access"]
fn live_indian_stock_screen_nse_archive_and_intraday() {
    let source = live_provider();
    let fixed = Settings {
        timeframe: Timeframe::DAY_1,
        depth: 16,
        cutoff: crate::format::parse_iso8601("2026-12-03T00:00:00Z").unwrap(),
    };
    let script = "//@version=6\nindicator('Official close check')\nplot(close)\nplot(ta.sma(close,3))\nplot(volume)";
    let scan = live_scan(source, script, fixed);
    for (id, result) in &scan.rows {
        let row = result.as_ref().unwrap();
        // NSE EQ bhavcopies for 30 Nov, 1 Dec and 2 Dec 2026 (see guide).
        let (closes, volume) = match id.symbol.as_str() {
            "NSE:INFY" => ([1184.4, 1176.7, 1156.0], 7394731.),
            "NSE:RELIANCE" => ([1383.4, 1369.1, 1349.1], 16139138.),
            _ => unreachable!(),
        };
        assert_eq!(row.bar_open, fixed.cutoff - 86_400_000);
        assert_near(row.values[0][1], closes[2]);
        assert_near(row.values[1][1], closes.iter().sum::<f64>() / 3.);
        assert_near(row.values[2][1], volume);
    }
    let point = Settings {
        timeframe: Timeframe::MINUTE_5,
        depth: 8,
        // 10:02 IST. Only the 09:55–10:00 bucket is complete.
        cutoff: crate::format::parse_iso8601("2026-12-02T04:32:00Z").unwrap(),
    };
    let scan = live_scan(source, script, point);
    for (id, result) in &scan.rows {
        let row = result.as_ref().unwrap();
        assert_eq!(row.bar_open, point.cutoff - 7 * 60_000);
        let minute = crate::service::fetch_klines_range(
            source,
            &id.api_symbol(),
            Timeframe::MINUTE_1,
            row.bar_open,
            row.bar_open + 5 * 60_000,
            5,
        )
        .unwrap();
        assert_eq!(minute.len(), 5);
        assert_near(row.values[0][1], minute[4].close);
        assert_near(row.values[2][1], minute.iter().map(|b| b.volume).sum());
    }
}

#[test]
fn indian_clock_filters_read_ist_and_unavailable_exchange_sessions_are_reported() {
    let id = InstrumentId::new(DataSource::IndMoney, "NSE:INFY");
    let bar = crate::format::parse_iso8601("2024-06-25T03:45:00Z").unwrap();
    let mut bars = history(&id, settings()).unwrap();
    bars.truncate(1);
    bars[0].open_time = bar;
    bars[0].close_time = bar + 59999;
    let setting = Settings {
        timeframe: Timeframe::MINUTE_1,
        ..settings()
    };
    let eval = |expr: &str| {
        Indicator::compile(
            &format!("//@version=6\nindicator('Clock')\nplot({expr})"),
            Default::default(),
        )
        .unwrap()
        .evaluate(&id, &bars, setting, Arc::default())
    };
    assert_eq!(
        eval("hour(time, syminfo.timezone)*100 + minute(time, syminfo.timezone)")
            .unwrap()
            .values[0][1],
        Some(915.)
    );
    assert!(
        eval("session.ismarket ? 1 : 0")
            .unwrap_err()
            .contains("calendar")
    );
}

#[test]
fn range_breakout_uses_twenty_prior_bars_and_requires_a_strict_close_outside() {
    let indicator = Indicator::compile(BREAKOUT, Default::default()).unwrap();
    let id = InstrumentId::new(DataSource::IndMoney, "NSE:INFY");
    let mut bars: Vec<_> = (0..21)
        .map(|i| Kline {
            open_time: 60_000 * i,
            close_time: 60_000 * (i + 1) - 1,
            open: 100.,
            low: 90.,
            high: 110.,
            close: 100.,
            volume: 10.,
        })
        .collect();
    let settings = Settings {
        timeframe: Timeframe::MINUTE_1,
        depth: 60,
        cutoff: 21 * 60_000,
    };
    for (close, direction) in [(111., 1.), (110., 0.), (90., 0.), (89., -1.)] {
        bars[20].high = 115.;
        bars[20].low = 85.;
        bars[20].close = close;
        let obs = indicator
            .evaluate(&id, &bars, settings, Default::default())
            .unwrap();
        assert_eq!(obs.values[1], [None, Some(110.)]);
        assert_eq!(obs.values[2], [None, Some(90.)]);
        assert_eq!(obs.values[3], [None, Some(direction)]);
        assert_eq!(obs.values[4][1], Some(direction.abs()));
    }
}

#[test]
#[ignore = "requires local INDmoney credentials and market-data access"]
fn live_ten_stock_range_breakout() {
    let source = live_provider();
    assert_eq!(source, DataSource::IndMoney);
    let settings = Settings {
        timeframe: Timeframe::MINUTE_5,
        depth: 120,
        cutoff: crate::service::now_ms(),
    };
    let ids = markets(NSE_EXAMPLE).unwrap();
    assert_eq!(ids.len(), 10);
    let scan = scan_symbols(ids, BREAKOUT, settings);
    println!("Cutoff {}", crate::format::iso8601(settings.cutoff));
    for (id, result) in &scan.rows {
        let row = result
            .as_ref()
            .unwrap_or_else(|e| panic!("{}: {e}", id.symbol));
        let bars = crate::service::fetch_klines_range(
            source,
            &id.api_symbol(),
            settings.timeframe,
            0,
            settings.cutoff,
            32,
        )
        .unwrap();
        let closed: Vec<_> = bars
            .iter()
            .filter(|b| b.close_time < settings.cutoff)
            .collect();
        assert!(closed.len() >= 21);
        let (current, previous) = closed.split_last().unwrap();
        let prior = &previous[previous.len() - 20..];
        let high = prior
            .iter()
            .map(|b| b.high)
            .fold(f64::NEG_INFINITY, f64::max);
        let low = prior.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
        let direction = if current.close > high {
            1.
        } else if current.close < low {
            -1.
        } else {
            0.
        };
        assert_eq!(row.bar_open, current.open_time);
        for (cell, expected) in
            row.values
                .iter()
                .zip([current.close, high, low, direction, direction.abs()])
        {
            assert_near(cell[1], expected);
        }
        println!(
            "{} {} {:.2} {:.2} {:.2} {:+}",
            id.symbol,
            crate::format::iso8601(row.bar_open),
            current.close,
            high,
            low,
            direction
        );
    }
}
