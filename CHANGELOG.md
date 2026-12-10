# Changelog

## 0.4.0 — 2026-12-10

- The macOS app is now sealed with a complete ad-hoc signature. The 0.4.0-rc.1 and earlier downloads showed as "damaged" on other Macs; 0.4.0 shows the usual unverified-developer prompt, which **System Settings → Privacy & Security → Open Anyway** allows.
- Rebuilt the Pine Screener. Pick a list, an indicator and a timeframe from one bar, scan, and filter and rank the results in memory, as on TradingView.
- Eight ready-made screens for breakouts and momentum: Breakout score, Range breakout, Volume breakout, Near 52-week high, Volatility squeeze, Stage 2 uptrend, Fresh golden cross and RSI momentum.
- Built-in lists of Indian large and mid caps, US mega caps and crypto majors (Binance, no account needed), next to your watchlists and a custom list.
- Filters as pills, with crossings, ranges, channels and true/false conditions on plots, shapes, arrows and alert conditions. Every row shows price, change, volume, relative volume and a trend line, and marks new matches.
- Export results as CSV. The screener remembers its last screen.
- Markets with no new bars are reported as unavailable instead of being screened on stale data.
- Another screen or a rescan over the same list within five minutes reuses the bars already fetched, so a 50-stock Indian scan runs at once the second time.
- Indicators that set drawing-only options such as `explicit_plot_zorder` can be screened; outputs shifted with `offset` are left out of the columns.
- The historical cutoff date of the previous screener is gone: a scan always reads up to the moment it starts.
- Updated `serde_json` to 1.0.157 for RUSTSEC-2026-0649, -0650 and -0659, and `serde` past its yanked release.

## 0.3.0 — 2026-12-06

- Open Screener from the top tab bar in any workspace. Search by company or ticker, add multiple stocks, and open results in chart tabs. Select a saved or bundled indicator, edit its inputs, and set plot or alert filters before scanning.
- Scan a ten-stock NSE example on INDmoney for closes outside the preceding 20-bar price range.

## 0.2.0 — 2026-12-03

- Run a Pine indicator across a stock watchlist in Pine Studio. Compare plots and alert conditions, filter crossovers, and rank results on closed bars.
- Choose a historical cutoff and inspect the provider, bar time and available history for each symbol.
- Verified INDmoney daily closes, three-session moving averages and volume for Infosys and Reliance against NSE reports. Verified five-minute closes and volume against their constituent minutes.

## 0.1.0

- First stable FakingView release for Apple Silicon Macs on macOS 14 or newer.
- Added a drag-to-Applications DMG alongside the ZIP, corresponding source and SHA-256 checksums.
- Includes read-only market data for Kite Connect, INDmoney and Groww.
- Backported DegenView fixes for Pine variable scoping, higher-timeframe requests and alerts.
- Improved live updates for charts built from smaller candles and precision for prices below 1.

## 0.1.0-beta.2 — 2026-11-19

- Added read-only INDmoney (INDstocks) and Groww market data with secure token setup and a live quote test.
- Added provider-specific instrument search, INR charts, historical candle paging and live REST watchlist quotes.
- Added both sources to Pine Studio, Pine symbol requests, watchlist import and MCP market tools.

## 0.1.0-beta.1 — 2026-11-19

First FakingView public preview, with an independent application identity and personal Kite Connect
market-data workflow.

### Added

- Personal Kite Connect login and daily request-token exchange in Settings.
- Secure API key/access-token persistence through the platform secret store.
- Indian exchange instrument search, historical OHLCV charts and WebSocket watchlist quotes.
- Stable exchange-qualified identities, daily instrument-token refresh and previous-close changes.
- IST-aware timestamp parsing, Indian trading-date calendar folds and bounded UTC intraday aggregation.
- Typed authentication/rate-limit errors, bounded responses, reconnect invalidation and stale-quote aging.
- Kite routing in watchlists, MCP market access, Pine requests and Pine Studio previews.
- FakingView application name, icons, bundle IDs, storage scope, repository documentation and artwork.

### Scope and known limitations

- Kite supplies market data only; no Kite order execution or INR portfolio/paper-account valuation.
- Chart candles refresh through REST; watchlist prices use WebSocket ticks with snapshot fallback.
- Live account authentication, data entitlement and market-hours streaming require user verification.
- The verified local distribution is macOS 14+ on Apple Silicon, without Developer ID/notarization.
- Indian holiday calendars, contract specifications and exchange-specific Pine session semantics remain unmodeled.

The source provenance and copyright notices are retained in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Each published release records its artifacts,
checksums, source commit and final validation results.
