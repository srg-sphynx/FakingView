use super::*;

#[test]
fn date_cutoffs_include_the_selected_day_and_never_reach_the_future() {
    let now = crate::format::parse_iso8601("2024-06-26T07:30:00Z").unwrap();
    assert_eq!(cutoff("", now), Ok(now));
    assert_eq!(cutoff("2024-06-26", now), Ok(now));
    assert_eq!(
        cutoff("2024-06-25", now),
        crate::format::parse_iso8601("2024-06-26T00:00:00Z").ok_or("")
    );
    for bad in ["2024-02-30", "2024-13-01", "2024-06-27", "24-6-25"] {
        assert!(cutoff(bad, now).is_err());
    }
}

#[test]
fn quick_start_indicators_expose_numeric_outputs() {
    for id in ["macd", "atr", "stochastic", "donchian-channels"] {
        let preset = crate::model::pine::bundled::find(id).unwrap();
        let indicator = Indicator::compile(preset.source, Default::default()).unwrap();
        assert!(!indicator.columns.is_empty(), "{id}");
    }
}

#[test]
#[ignore = "renders the screener for visual inspection"]
fn gallery_of_pine_screener() {
    use crate::host::pine::screener::Observation;
    use crate::ui::render_tests::Screen;
    let source = "//@version=6\nindicator('Momentum')\nplot(ta.sma(close,3),'SMA')\nplot(ta.rsi(close,3),'RSI')";
    let mut screener = Screener {
        source: source.to_owned(),
        symbols: "NSE:INFY, NSE:RELIANCE".into(),
        through: "2024-06-25".into(),
        ..Default::default()
    };
    let now = crate::format::parse_iso8601("2024-06-26T00:00:00Z").unwrap();
    let ids = screener::markets(&screener.symbols).unwrap();
    let mut scan = Scan::new(
        Indicator::compile(source, Default::default()).unwrap(),
        Settings {
            timeframe: Timeframe::DAY_1,
            depth: 500,
            cutoff: now,
        },
        ids.clone(),
    );
    scan.cancel();
    for (id, (sma, rsi)) in ids.into_iter().zip([
        (1533.9333333333, 89.0640394089),
        (2899.8833333333, 41.6801195815),
    ]) {
        scan.rows.push((
            id,
            Ok(Observation {
                bar_open: now - 86_400_000,
                bars: 6,
                values: vec![[None, Some(sma)], [None, Some(rsi)]],
            }),
        ));
    }
    screener.scan = Some(scan);
    let mut screen = Screen::new(egui::vec2(960., 580.));
    let mut out = None;
    for _ in 0..3 {
        out = Some(screen.run(vec![], |ui| {
            screener.show(ui, Some(("Momentum", source)), &Default::default())
        }));
    }
    screen.save("pine-screener", out.unwrap());
}
