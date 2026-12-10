use super::export;
use super::filter::{Filter, Operand, Operator, Pair, evaluate, format_number};
use super::snapshot::{Snapshot, compact_volume, price_text, signed_percent, value_text};
use super::{preset, universe};
use crate::model::{DataSource, Kline};
use std::collections::HashMap;

fn table(rows: &[(&str, Pair)]) -> HashMap<String, Pair> {
    rows.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

fn check(filter: &Filter, rows: &HashMap<String, Pair>) -> Option<bool> {
    filter.matches(&|title| rows.get(title).copied())
}

#[test]
fn comparisons_read_the_latest_closed_bar() {
    let rows = table(&[("RSI", [Some(55.0), Some(62.0)])]);
    let cases = [
        (Operator::Greater, 60.0, true),
        (Operator::Greater, 62.0, false),
        (Operator::GreaterOrEqual, 62.0, true),
        (Operator::Less, 62.0, false),
        (Operator::LessOrEqual, 62.0, true),
        (Operator::Equal, 62.0, true),
        (Operator::NotEqual, 62.0, false),
    ];
    for (operator, value, expected) in cases {
        let filter = Filter::new("RSI", operator, Operand::Value(value));
        assert_eq!(
            check(&filter, &rows),
            Some(expected),
            "{operator:?} {value}"
        );
    }
}

#[test]
fn crossings_match_pine_boundaries() {
    // Pine's ta.crossover: above now, at or below before.
    let rows = table(&[
        ("Fast", [Some(4.0), Some(7.0)]),
        ("Slow", [Some(4.0), Some(6.0)]),
    ]);
    let up = Filter::new("Fast", Operator::CrossingUp, Operand::Value(4.0));
    assert_eq!(check(&up, &rows), Some(true));
    let up = Filter::new("Fast", Operator::CrossingUp, Operand::Value(7.0));
    assert_eq!(check(&up, &rows), Some(false));
    let against = Filter::new("Fast", Operator::CrossingUp, Operand::Output("Slow".into()));
    assert_eq!(check(&against, &rows), Some(true));
    let down = Filter::new(
        "Slow",
        Operator::CrossingDown,
        Operand::Output("Fast".into()),
    );
    assert_eq!(check(&down, &rows), Some(true));
    let either = Filter::new("Slow", Operator::Crossing, Operand::Output("Fast".into()));
    assert_eq!(check(&either, &rows), Some(true));
    let missing = table(&[("Fast", [None, Some(7.0)])]);
    assert_eq!(check(&up, &missing), None);
}

#[test]
fn ranges_and_channels_accept_edges_in_either_order() {
    let rows = table(&[("RSI", [Some(85.0), Some(70.0)])]);
    let within = Filter::range("RSI", Operator::WithinRange, 80.0, 60.0);
    assert_eq!(check(&within, &rows), Some(true));
    let outside = Filter::range("RSI", Operator::OutsideRange, 60.0, 80.0);
    assert_eq!(check(&outside, &rows), Some(false));
    let entering = Filter::range("RSI", Operator::EnteringChannel, 60.0, 80.0);
    assert_eq!(check(&entering, &rows), Some(true));
    let exiting = Filter::range("RSI", Operator::ExitingChannel, 60.0, 80.0);
    assert_eq!(check(&exiting, &rows), Some(false));
    let edge = table(&[("RSI", [Some(80.0), Some(80.0)])]);
    assert_eq!(check(&within, &edge), Some(true));
}

#[test]
fn conditions_are_true_when_nonzero() {
    let rows = table(&[("Fired", [Some(0.0), Some(1.0)])]);
    let yes = Filter::new("Fired", Operator::IsTrue, Operand::default());
    let no = Filter::new("Fired", Operator::IsFalse, Operand::default());
    assert_eq!(check(&yes, &rows), Some(true));
    assert_eq!(check(&no, &rows), Some(false));
}

#[test]
fn an_unknown_never_passes_but_a_failure_decides() {
    let rows = table(&[("A", [None, Some(1.0)]), ("B", [None, None])]);
    let lookup = |title: &str| rows.get(title).copied();
    let unknown = Filter::new("B", Operator::Greater, Operand::Value(0.0));
    let pass = Filter::new("A", Operator::Greater, Operand::Value(0.0));
    let fail = Filter::new("A", Operator::Less, Operand::Value(0.0));
    assert_eq!(evaluate(&[pass.clone(), unknown.clone()], &lookup), None);
    assert_eq!(evaluate(&[unknown, fail], &lookup), Some(false));
    assert_eq!(evaluate(&[pass], &lookup), Some(true));
    assert_eq!(evaluate(&[], &lookup), Some(true));
    let gone = Filter::new("Removed", Operator::IsTrue, Operand::default());
    assert_eq!(evaluate(&[gone], &lookup), None);
}

#[test]
fn summaries_read_like_the_pills() {
    assert_eq!(
        Filter::range("RSI", Operator::WithinRange, 60.0, 80.0).summary(),
        "RSI within 60 – 80"
    );
    assert_eq!(
        Filter::new("Fast", Operator::CrossingUp, Operand::Output("Slow".into())).summary(),
        "Fast crosses up Slow"
    );
    assert_eq!(format_number(1.50), "1.5");
    assert_eq!(format_number(-0.0), "0");
}

fn bar(close: f64, volume: f64) -> Kline {
    Kline {
        open_time: 0,
        close_time: 0,
        open: close,
        high: close,
        low: close,
        close,
        volume,
    }
}

#[test]
fn snapshot_reads_change_and_relative_volume() {
    let mut bars: Vec<_> = (0..20).map(|_| bar(100.0, 10.0)).collect();
    bars.push(bar(105.0, 30.0));
    let snapshot = Snapshot::from_bars(&bars).unwrap();
    assert_eq!(snapshot.close, 105.0);
    assert!((snapshot.change.unwrap() - 5.0).abs() < 1e-9);
    assert!((snapshot.relative_volume.unwrap() - 3.0).abs() < 1e-9);
    assert_eq!(snapshot.trail.len(), 21);
    let short = Snapshot::from_bars(&bars[..5]).unwrap();
    assert_eq!(short.relative_volume, None);
    assert_eq!(Snapshot::from_bars(&[bar(1.0, 1.0)]).unwrap().change, None);
    assert_eq!(Snapshot::from_bars(&[]), None);
}

#[test]
fn numbers_are_written_short() {
    assert_eq!(compact_volume(950.0), "950");
    assert_eq!(compact_volume(12_400.0), "12.4K");
    assert_eq!(compact_volume(3_214_000.0), "3.21M");
    assert_eq!(compact_volume(1_050_000_000.0), "1.05B");
    assert_eq!(compact_volume(9_004_000_000_000.0), "9.00T");
    assert_eq!(price_text(2.8123), "2.81");
    assert_eq!(price_text(67_432.19), "67,432.19");
    assert_eq!(price_text(0.6003), "0.6003");
    assert_eq!(price_text(0.123), "0.1230");
    assert_eq!(price_text(0.04884), "0.04884");
    assert_eq!(price_text(0.000_003_67), "0.00000367");
    assert_eq!(value_text(10.0), "10");
    assert_eq!(value_text(20.044), "20.04");
    assert_eq!(value_text(0.0544), "0.0544");
    assert_eq!(value_text(-0.000_012_34), "-0.00001234");
    assert_eq!(value_text(-0.000_000_000_01), "0.0000");
    assert_eq!(signed_percent(2.345), "+2.35%");
    assert_eq!(signed_percent(-0.8), "−0.80%");
    assert_eq!(signed_percent(0.001), "0.00%");
}

#[test]
fn csv_quotes_only_what_needs_it() {
    let header = vec!["Symbol".to_owned(), "Note".to_owned()];
    let rows = vec![vec!["NSE:M&M".to_owned(), "a, \"b\"".to_owned()]];
    assert_eq!(
        export::csv(&header, &rows),
        "Symbol,Note\r\nNSE:M&M,\"a, \"\"b\"\"\"\r\n"
    );
    assert_eq!(
        export::file_name("Range breakout", "1D", "2026-12-10"),
        "pine-screen-range-breakout-1D-2026-12-10.csv"
    );
}

#[test]
fn presets_and_universes_have_unique_ids() {
    let mut ids: Vec<_> = preset::ALL.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), preset::ALL.len());
    assert!(preset::find(preset::DEFAULT).is_some());
    for universe in &universe::ALL {
        let markets = universe.markets(universe.sources()[0]);
        let mut keys: Vec<_> = markets.iter().map(|m| m.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), universe.len(), "{}", universe.id);
    }
    let india = universe::find("india-large-caps").unwrap();
    let kite = india.markets(DataSource::Kite);
    assert_eq!(kite[0].source, DataSource::Kite);
    assert_eq!(kite[0].symbol, "NSE:RELIANCE");
    // A source the list cannot be scanned on falls back to its default.
    assert_eq!(
        india.markets(DataSource::Binance)[0].source,
        DataSource::IndMoney
    );
}
