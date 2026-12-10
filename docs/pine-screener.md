# Pine Screener

The Pine Screener runs one Pine indicator over a list of symbols and shows, for each symbol, the
indicator's values on the latest closed bar. Filters on those values narrow the list to the
symbols that match, and any column ranks them. It works the way TradingView's Pine Screener does:
pick a list, pick an indicator, pick a timeframe, scan, then filter and sort the results in memory.

Open it with **Screener** in the top tab bar or **View → Screener**. Pine Studio has the same page
under its **Screener** button, where it can also scan the script in the editor.

## The bar

From left to right:

- **List**: the symbols to screen. Four built-in lists: *India large caps* (50 NSE names),
  *India midcap movers* (30), *US mega caps* (30) and *Crypto majors* (30 Binance USDT pairs). The
  Indian lists choose their data source under **Data from** (INDmoney, Kite or Groww); US lists use
  Alpaca; crypto uses Binance, which needs no account. Your watchlists appear below them. **Edit
  custom list…** takes symbols one per line or comma-separated, with an optional provider prefix:

  ```text
  NSE:INFY, GROWW:NSE:RELIANCE, INDMONEY:NSE:TCS, NASDAQ:AAPL
  ```

  **Add symbol…** (or ⌘K in the Screener tab) adds stocks through the symbol picker. Adding to a
  built-in list turns it into a custom list that starts with that list's symbols.
- **Indicator**: a ready-made screen, a built-in indicator, or one of your saved Pine indicators.
  In Pine Studio, **Editor** scans the script being edited with the Studio's input values.
- **Timeframe**: 1m to 1M, and how many bars of history each symbol reads (120 to 1,000).
- **Inputs**: the indicator's inputs. Changing one marks the results stale until you rescan.
- **Columns**: which indicator outputs show as columns. The first ten show at first, hidden plots
  (`display = display.none`) only when you add them.
- **Add symbol** and **Export** (the results as CSV, with full-precision values) on the right.

**Scan** (⌘↩) fetches every symbol's history and runs the indicator, four symbols at a time,
with a progress bar. Kite, Groww and INDmoney answer one request at a time, so a 50-stock scan
on them takes a minute or two; for the next five minutes (within the same bar) another screen or a
rescan over the same list reuses those bars and runs at once. Changing the list, indicator, inputs or timeframe turns the button into
**Rescan**; filters, sorting and columns apply to the results already in memory at once.

## Ready-made screens

Each screen is a Pine indicator bundled with the app, with filters and a ranking that suit it. The
filters are a starting point: edit or remove them like any other.

| Screen | Finds | Starts with |
| --- | --- | --- |
| Breakout score | A 0–100 score: trend (25), nearness to the 252-bar high (25), relative volume (25), RSI (15), tightening ATR (10) | Score ≥ 60, highest first |
| Range breakout | A close above the prior 20-bar high (or below the low) | Upside breakout is true |
| Volume breakout | A range breakout on at least twice the average volume | Breakout on volume is true |
| Near 52-week high | A close within 5 % of the 252-bar high | Near 52-week high is true |
| Volatility squeeze | Bollinger Bands inside the Keltner Channel: a coiled range | In squeeze is true, longest squeeze first |
| Stage 2 uptrend | Minervini's trend template: close > SMA 50 > SMA 150 > a rising SMA 200, at least 30 % above the yearly low and within 25 % of the high | Trend template is true |
| Fresh golden cross | The fast EMA above the slow EMA by under 3 % | Fast EMA > Slow EMA, Spread % < 3 |
| RSI momentum | RSI between 60 and 80 | RSI within 60 – 80, highest first |

The scores and conditions rank setups by how they look now. They do not forecast returns, and a
screen is a list to study, not a signal to trade.

## Filters

Each filter is a pill: "RSI within 60 – 80". Click one to edit it, ✕ to remove it, **Filter** to
add one on any output. Every filter must pass for a row to match.

- Numeric outputs (`plot`, `plotarrow`): greater/less than (or equal), equal, not equal; crossing,
  crossing up, crossing down; within or outside a range; entering or exiting a channel. A value can
  be a number or another output (Fast EMA > Slow EMA).
- Conditions (`alertcondition`, `plotshape`, `plotchar`): is true, is false.
- Crossings and channels compare the latest closed bar with the one before it, as Pine's
  `ta.crossover` does: crossing up means above now and at or below before.

**Matches** shows the matching rows, **All rows** every symbol scanned. A symbol that newly matches
since the last scan of the same screen carries a **NEW** mark.

## Reading the results

- Every row shows the last closed bar's price, change, volume, relative volume (against the mean of
  the 20 bars before it) and a 40-bar trend line, then the indicator's outputs. Conditions read
  ✓ Yes or No.
- Click a column heading to sort, again to reverse. Click a row to open its chart in a new tab;
  right-click to copy the symbol.
- Each symbol runs in a fresh Pine session with the same script, inputs and cutoff (the moment the
  scan started). A bar counts once its close time is before the cutoff.
- **N unavailable** lists symbols that could not be screened and why: a provider error, a script
  error, too little history for a filter, or a market with no new bars for five bars (at least four
  days), which is likely halted or delisted, rather than matching on stale data.
- A missing value shows as a dash. A scan never sends notifications or places orders.
- The page remembers its list, indicator, inputs, timeframe, filters, sort and columns on this Mac
  (the `screener.screen` setting).

## Limits

The screener runs candle-local indicators in FakingView's Pine runtime. Strategies, libraries as the
top-level script, `request.*` data calls, `timenow` and features the compiler reports as unsupported
produce a diagnostic, as does an indicator declared on another `timeframe`. Options that only change
the drawing (`explicit_plot_zorder`, line styles, formats) are ignored. An output shifted with
`offset` (an Ichimoku cloud drawn 26 bars ahead) is left out of the columns: its value on the last
bar is not what the chart draws there. Recursive indicators depend on the history they start from, so history length,
feed adjustments and interval alignment can make values differ slightly from another terminal. Indian
daily bars carry a UTC trading-date label, so the current day becomes eligible at midnight UTC.

## Accuracy checks

The checked-in fixture contains the EQ-series OHLC, official closing price and traded quantity for INFY and RELIANCE across six trading sessions. The tests translate those exchange records into each broker’s wire format and pass them through the actual Kite, Groww and INDmoney parsers and the multi-stock Pine scan. They check numerical SMA and Wilder RSI, traded quantity, threshold membership, incomplete history and the common scan cutoff.

For 25 June 2024, three-session SMA is 1,533.933333 for INFY and 2,899.883333 for RELIANCE. Three-change Wilder RSI is 89.064039 and 41.680120 respectively, using the six-session history beginning 18 June. Only INFY passes RSI above 50. These are historical, unadjusted exchange records. [18 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_18062024.csv), [19 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_19062024.csv), [20 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_20062024.csv), [21 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_21062024.csv), [24 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_24062024.csv), [25 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_25062024.csv).

Run the offline checks with `cargo test --locked --lib screener`. For a read-only authenticated check, set `FAKINGVIEW_SCREEN_PROVIDER` to `KITE`, `GROWW` or `INDMONEY`. Kite uses its existing `FAKINGVIEW_KITE_API_KEY` and `FAKINGVIEW_KITE_ACCESS_TOKEN`. The Groww and INDmoney tests use `FAKINGVIEW_SCREEN_TOKEN` in the test process’s in-memory credential store. Run `cargo test --locked --lib live_indian_stock_screen -- --ignored` to screen two NSE stocks and compare each result with a separate short historical request. `live_india_large_caps_run_every_preset` runs every ready-made screen over the 50 India large caps, and `live_india_large_caps_run_saved_scripts` runs every indicator in the folder `FAKINGVIEW_SCREEN_SCRIPTS` names (such as the app's `Scripts` folder) and lists which of its conditions hold.

The dated authenticated regression uses official EQ closes and quantities from 2 December 2026 and three-session averages from the two preceding sessions. It also checks the last completed five-minute candle as of 10:02 IST against its five individual minutes. [30 November](https://archives.nseindia.com/products/content/sec_bhavdata_full_30112026.csv), [1 December](https://archives.nseindia.com/products/content/sec_bhavdata_full_01122026.csv), [2 December](https://archives.nseindia.com/products/content/sec_bhavdata_full_02122026.csv).
