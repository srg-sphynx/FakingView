# Pine Screener

Click **Screener** in the top tab bar from any chart, Portfolio, or Pine Studio window. This opens a dedicated tab and keeps the original tab available. On Mac you can also use **View → Screener**.

Choose **Search by company or ticker** or press **⌘K** (**Ctrl+K** on Windows/Linux) inside the screener. Start typing a company name or symbol, choose a provider if needed, and click a suggestion or press **Return** to add it. Continue adding stocks in the same search, then press **Escape** to return to the scan. **Clear stocks** starts a new selection. Click a market in the scan results to open its chart in a separate tab.

The workspace starts with ten NSE stocks on INDmoney and the **Range breakout** indicator on five-minute bars. Connect **Settings → INDmoney** and click **Scan**. For each stock, the latest completed close is compared with the highest high and lowest low of the preceding 20 completed bars. A close above the high gives Direction +1, below the low gives −1, and equality gives 0. Both breakout directions pass the initial **Breakout above 0** filter. Remove that filter to see all ten stocks, including non-matches. A fresh connection after market close returns the latest available completed session.

Select a saved watchlist or edit the symbols. The indicator selector includes bundled studies such as Ichimoku Cloud and your locally saved Pine indicators. Open **Indicator inputs** to edit the selected study, add filters on its plots and alert conditions, and click **Scan**. Editing inputs or the source requires a new scan. Adjusting output filters updates the existing rows immediately.

For work on an unsaved script, open **Pine Studio → Screener**. Select MACD, ATR, Stochastic or Donchian Channels for a quick scan. To use your own indicator, open it in the Studio script picker and select the editor entry in the screener. It runs the current editor text and the overrides from the Studio Inputs drawer. The four bundled choices use their defaults.

Load a saved watchlist or enter symbols, one per line or on one comma-separated line. For example, this scans Infosys on Kite, Reliance on Groww, TCS on INDmoney and Apple on Alpaca:

```text
NSE:INFY, GROWW:NSE:RELIANCE, INDMONEY:NSE:TCS, NASDAQ:AAPL
```

Set the interval, history length (2–5,000 bars) and optional **Through (UTC)** date, then choose **Run screen**. A blank date uses the instant you start the scan. A historical date includes that UTC calendar day. The table shows the provider, exchange-qualified ticker, bar opening time and actual bar count. Each provider needs its usual market-data credentials and history entitlement.

**Add filter** compares a numeric plot or alert condition with a number or another plot. All filters must pass. For example, select the MACD output, **Crosses above**, and Signal to find symbols where MACD was at or below Signal on the previous closed bar and above it on the latest closed bar. Click a column heading to rank the results. Filters and sorting operate on the scan already in memory.

## Reading the results

- Each symbol runs in a fresh Pine session with the same script, inputs and cutoff. Repeated entries on one provider run once. The same ticker on two providers produces two rows.
- The screener uses the provider’s historical OHLCV and FakingView’s candle buckets. A bar qualifies when its recorded close time precedes the cutoff. Indian daily bars carry a UTC trading-date label, so the current day becomes eligible at midnight UTC. Missing sessions and provider delays can give two symbols different latest bar dates.
- A scan reads up to the requested history length. Newly listed instruments and provider limits can yield fewer bars. Recursive indicators depend on their starting history. Feed adjustments, interval alignment and history length can affect comparisons with another terminal.
- Top-level numeric `plot()` outputs use their calculated values. Top-level `alertcondition()` outputs use 1 for true and 0 for false. Missing plot values appear as **n/a**. **Review unavailable results** identifies provider errors, script failures and rows missing data required by a filter. A scan never sends notifications or places orders.
- This version supports candle-local indicators in FakingView’s Pine runtime. Strategies, libraries as the top-level script, `request.*` data calls, `timenow` and compiler-diagnosed unsupported features produce a diagnostic. Time and session expressions follow FakingView’s Pine semantics. For Indian intraday clock filters, pass `syminfo.timezone` (Asia/Kolkata) to the calendar function. Indian screens that need `session.is*` flags report an unavailable exchange session calendar.

## Accuracy checks

The checked-in fixture contains the EQ-series OHLC, official closing price and traded quantity for INFY and RELIANCE across six trading sessions. The tests translate those exchange records into each broker’s wire format and pass them through the actual Kite, Groww and INDmoney parsers and the multi-stock Pine scan. They check numerical SMA and Wilder RSI, traded quantity, threshold membership, incomplete history and the common scan cutoff.

For 25 June 2024, three-session SMA is 1,533.933333 for INFY and 2,899.883333 for RELIANCE. Three-change Wilder RSI is 89.064039 and 41.680120 respectively, using the six-session history beginning 18 June. Only INFY passes RSI above 50. These are historical, unadjusted exchange records. [18 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_18062024.csv), [19 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_19062024.csv), [20 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_20062024.csv), [21 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_21062024.csv), [24 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_24062024.csv), [25 June](https://archives.nseindia.com/products/content/sec_bhavdata_full_25062024.csv).

Run the offline checks with `cargo test --locked --lib screener`. For a read-only authenticated check, set `FAKINGVIEW_SCREEN_PROVIDER` to `KITE`, `GROWW` or `INDMONEY`. Kite uses its existing `FAKINGVIEW_KITE_API_KEY` and `FAKINGVIEW_KITE_ACCESS_TOKEN`. The Groww and INDmoney tests use `FAKINGVIEW_SCREEN_TOKEN` in the test process’s in-memory credential store. Run `cargo test --locked --lib live_indian_stock_screen -- --ignored` to screen two NSE stocks and compare each result with a separate short historical request.

The dated authenticated regression uses official EQ closes and quantities from 2 December 2026 and three-session averages from the two preceding sessions. It also checks the last completed five-minute candle as of 10:02 IST against its five individual minutes. [30 November](https://archives.nseindia.com/products/content/sec_bhavdata_full_30112026.csv), [1 December](https://archives.nseindia.com/products/content/sec_bhavdata_full_01122026.csv), [2 December](https://archives.nseindia.com/products/content/sec_bhavdata_full_02122026.csv).
