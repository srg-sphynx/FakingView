use super::*;
use crate::host::pine::screener::Observation;
use crate::model::DataSource;
use crate::model::screener::config::SortKey;
use crate::model::screener::filter::{Operand, Operator};
use crate::model::screener::snapshot::Snapshot;
use crate::ui::render_tests::Screen;

/// A Breakout score page with a finished scan of `count` India large caps, values made up but
/// shaped like the real thing.
fn scanned_page(count: usize) -> ScreenerPage {
    let mut page = ScreenerPage::for_tab();
    let preset = preset::find("breakout-score").unwrap();
    let indicator = Indicator::compile(preset.source, Default::default()).unwrap();
    page.schema_source = preset.source.to_owned();
    page.schema = Some(Ok(Schema {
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
    }));
    let markets: Vec<_> = page.markets().into_iter().take(count).collect();
    page.config.list = ListRef::Custom;
    page.config.custom.clone_from(&markets);
    let settings = Settings {
        timeframe: Timeframe::DAY_1,
        depth: 320,
        cutoff: crate::format::parse_iso8601("2026-12-10T10:00:00Z").unwrap(),
    };
    let mut scan = Scan::new(indicator, settings, markets.clone());
    scan.cancel();
    for (i, id) in markets.into_iter().enumerate() {
        if i == 7 {
            scan.rows.push((
                id,
                Err("INDmoney returned no candles for this symbol.".into()),
            ));
            continue;
        }
        let seed = (i as f64 * 37.0) % 23.0;
        let score = 92.0 - seed * 3.4;
        let base = 400.0 + seed * 113.0;
        let drift = if i % 3 == 0 { -0.6 } else { 1.0 };
        let trail: Vec<f32> = (0..40)
            .map(|t| (base + drift * t as f64 * 1.8 + ((t as f64) * 0.9 + seed).sin() * 9.0) as f32)
            .collect();
        let close = f64::from(*trail.last().unwrap());
        scan.rows.push((
            id,
            Ok(Observation {
                bar_open: settings.cutoff - 86_400_000,
                bars: 320,
                values: vec![
                    [Some(score - 4.0), Some(score)],
                    [Some(-3.0), Some(-seed * 0.6)],
                    [Some(1.0), Some(0.6 + seed * 0.12)],
                    [Some(55.0), Some(48.0 + seed)],
                    [Some(0.0), Some(if score >= 70.0 { 1.0 } else { 0.0 })],
                ],
                snapshot: Snapshot {
                    close,
                    change: Some(drift * (0.4 + seed * 0.11)),
                    volume: 1.2e6 + seed * 3.1e5,
                    relative_volume: Some(0.6 + seed * 0.12),
                    trail,
                },
            }),
        ));
    }
    page.scan_key = page.current_key(None);
    page.scanned_at = Some(settings.cutoff);
    page.scan = Some(scan);
    page
}

#[test]
fn filters_rank_and_count_the_scan_in_memory() {
    let mut page = scanned_page(12);
    let scan = page.scan.take().unwrap();
    let counts = summary::counts(&page, &scan);
    assert_eq!(counts.failed, 1);
    let scores: Vec<f64> = scan
        .rows
        .iter()
        .filter_map(|(_, r)| r.as_ref().ok())
        .map(|o| o.values[0][1].unwrap())
        .collect();
    assert_eq!(
        counts.matches,
        scores.iter().filter(|s| **s >= 60.0).count()
    );
    // Export follows the table: matches only, ranked by score, highest first.
    let (header, rows) = table::export_rows(&page, &scan);
    assert_eq!(header[0], "Symbol");
    assert_eq!(header.last().unwrap(), "Matches filters");
    let exported: Vec<f64> = rows.iter().map(|r| r[7].parse().unwrap()).collect();
    assert!(exported.windows(2).all(|w| w[0] >= w[1]), "{exported:?}");
    assert_eq!(exported.len(), counts.matches);
    page.config
        .filters
        .push(Filter::new("RSI", Operator::Greater, Operand::Value(1e9)));
    assert_eq!(summary::counts(&page, &scan).matches, 0);
    page.config.show_all = true;
    assert_eq!(table::export_rows(&page, &scan).1.len(), 12);
    page.config.sort = Some((SortKey::Symbol, false));
    let symbols: Vec<_> = table::export_rows(&page, &scan)
        .1
        .into_iter()
        .map(|r| r[0].clone())
        .collect();
    assert!(symbols.windows(2).all(|w| w[0] <= w[1]));
    page.scan = Some(scan);
}

#[test]
fn changing_the_screen_marks_results_stale_but_filters_do_not() {
    let mut page = scanned_page(4);
    assert!(!page.stale(None));
    page.config.filters.clear();
    page.config.sort = None;
    assert!(!page.stale(None));
    page.config.timeframe = Timeframe::HOUR_1;
    assert!(page.stale(None));
    page.config.timeframe = Timeframe::DAY_1;
    page.add_stock(InstrumentId::new(DataSource::Binance, "BTCUSDT"));
    assert!(page.stale(None));
}

#[test]
fn picked_symbols_extend_the_list_being_screened_once() {
    let mut page = ScreenerPage::for_tab();
    let before = page.markets().len();
    let coin = InstrumentId::new(DataSource::Binance, "ETHUSDT");
    page.add_stock(coin.clone());
    page.add_stock(coin.clone());
    let markets = page.markets();
    assert_eq!(markets.len(), before + 1);
    assert_eq!(markets.last(), Some(&coin));
    assert_eq!(page.config.list, ListRef::Custom);
}

#[test]
fn a_preset_brings_its_filters_and_ranking_and_a_new_indicator_clears_them() {
    let mut page = ScreenerPage::for_tab();
    let ctx = egui::Context::default();
    page.apply(&ctx, Change::Preset("rsi-momentum"), None);
    assert_eq!(page.config.filters[0].operator, Operator::WithinRange);
    assert_eq!(
        page.config.sort,
        Some((SortKey::Output("RSI".into()), true))
    );
    page.apply(
        &ctx,
        Change::Indicator(IndicatorRef::Bundled("macd".into()), None),
        None,
    );
    assert!(page.config.filters.is_empty());
    assert_eq!(page.indicator(None).unwrap().0, "MACD");
}

#[test]
#[ignore = "renders the screener for visual inspection"]
fn gallery_of_the_pine_screener() {
    for (theme, suffix) in [
        (theme::AppTheme::Dark, "dark"),
        (theme::AppTheme::Light, "light"),
    ] {
        let mut screen = Screen::new(vec2(1280.0, 760.0));
        theme::apply(&screen.ctx, theme);
        let mut page = scanned_page(14);
        page.previous_matches = Some(HashSet::new());
        let mut out = None;
        for _ in 0..4 {
            out = Some(screen.run(vec![], |ui| page.show(ui, None)));
        }
        screen.save(&format!("pine-screener-results-{suffix}"), out.unwrap());

        let mut fresh = scanned_page(14);
        fresh.scan = None;
        let mut out = None;
        for _ in 0..4 {
            out = Some(screen.run(vec![], |ui| fresh.show(ui, None)));
        }
        screen.save(&format!("pine-screener-ready-{suffix}"), out.unwrap());

        let mut narrow = Screen::new(vec2(820.0, 560.0));
        theme::apply(&narrow.ctx, theme);
        let mut page = scanned_page(8);
        page.config
            .filters
            .push(Filter::range("RSI", Operator::WithinRange, 50.0, 80.0));
        let mut out = None;
        for _ in 0..4 {
            out = Some(narrow.run(vec![], |ui| page.show(ui, None)));
        }
        narrow.save(&format!("pine-screener-narrow-{suffix}"), out.unwrap());
    }
    theme::apply(&egui::Context::default(), theme::AppTheme::Dark);
}

/// Presses and releases the primary button at `pos`, a frame each.
fn click(screen: &mut Screen, page: &mut ScreenerPage, pos: egui::Pos2) -> egui::FullOutput {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    screen.run(vec![egui::Event::PointerMoved(pos)], |ui| {
        page.show(ui, None)
    });
    screen.run(vec![press(true)], |ui| page.show(ui, None));
    screen.run(vec![press(false)], |ui| page.show(ui, None));
    let mut out = None;
    for _ in 0..2 {
        out = Some(screen.run(vec![], |ui| page.show(ui, None)));
    }
    out.unwrap()
}

#[test]
fn a_picker_inside_the_filter_editor_opens_without_closing_the_editor() {
    let mut screen = Screen::new(vec2(1280.0, 760.0));
    let mut page = scanned_page(6);
    page.panel = Some(Panel::Filter(0));
    for _ in 0..3 {
        screen.run(vec![], |ui| page.show(ui, None));
    }
    let editor = screen
        .ctx
        .memory(|m| m.area_rect(egui::Id::new("screener-filter-editor")))
        .expect("the editor is drawn");
    assert!(!egui::Popup::is_any_open(&screen.ctx));

    // The Output picker: below the arrow, the padding and the "Output" caption.
    let picker = egui::pos2(
        editor.left() + 60.0,
        editor.top() + 9.0 + 15.0 + 14.0 + 6.0 + 12.0,
    );
    let out = click(&mut screen, &mut page, picker);
    assert!(
        egui::Popup::is_any_open(&screen.ctx),
        "the Output picker's menu opens"
    );
    assert_eq!(page.panel, Some(Panel::Filter(0)), "the editor stays open");
    screen.save("pine-screener-filter-picker", out);

    // A click elsewhere closes the picker's menu first, then the editor.
    let away = egui::pos2(1200.0, 700.0);
    click(&mut screen, &mut page, away);
    assert!(!egui::Popup::is_any_open(&screen.ctx));
    assert_eq!(page.panel, Some(Panel::Filter(0)));
    click(&mut screen, &mut page, away);
    assert_eq!(page.panel, None);
}
