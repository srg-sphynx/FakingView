//! The results: one row per symbol with its logo, last price, change, volume, relative volume and
//! a trail of recent closes, then the indicator's outputs. Headers sort; a row opens its chart and
//! has a menu. Before the first scan the symbols are listed with empty values.

use super::{Output, ScreenerPage, lookup, sort_value};
use crate::host::pine::screener::{Observation, OutputKind, Scan};
use crate::model::InstrumentId;
use crate::model::market::trend::Trend;
use crate::model::screener::config::SortKey;
use crate::model::screener::snapshot::{
    compact_volume, price_text as format_price, signed_percent, value_text as format_value,
};
use crate::ui::icons::{self, Icon};
use crate::ui::kit::{self, MEDIUM, REGULAR, SEMIBOLD, size, sparkline};
use crate::ui::theme;
use eframe::egui::{self, Align2, Color32, Rect, Sense, Ui, pos2, vec2};
use egui_extras::{Column, TableBuilder};

const ROW_HEIGHT: f32 = 40.0;
const HEADER_HEIGHT: f32 = 30.0;
const LOGO: f32 = 22.0;

/// A table row: a symbol and, once scanned, its result and whether it passed.
struct Row<'a> {
    id: &'a InstrumentId,
    result: Option<&'a Result<Observation, String>>,
    passes: Option<bool>,
    new: bool,
}

/// The fixed market columns, before the indicator's.
const MARKET: [(SortKey, &str, f32); 4] = [
    (SortKey::Price, "Price", 96.0),
    (SortKey::Change, "Chg %", 78.0),
    (SortKey::Volume, "Volume", 80.0),
    (SortKey::RelativeVolume, "Rel vol", 84.0),
];

pub(super) fn show(ui: &mut Ui, page: &mut ScreenerPage) {
    let markets = page.markets();
    let area = ui.available_rect_before_wrap();
    if markets.is_empty() && page.scan.is_none() {
        let detail = if page.opens_charts {
            "Choose a list in the symbols menu, or add symbols with ⌘K."
        } else {
            "Choose a list in the symbols menu, or edit the custom list."
        };
        kit::empty_state(ui, area, Icon::List, "No symbols to screen", detail);
        return;
    }
    let scan = page.scan.take();
    let rows = rows(page, scan.as_ref(), &markets);
    if let Some(scan) = &scan
        && rows.is_empty()
        && !scan.busy()
    {
        if scan.rows.iter().any(|(_, r)| r.is_ok()) {
            let detail = format!(
                "None of the {} symbols meets every filter on the last closed bar. Loosen a filter, or show all rows.",
                scan.rows.len()
            );
            kit::empty_state(ui, area, Icon::Filter, "No matches", &detail);
        }
    } else {
        table(ui, page, scan.as_ref(), &rows);
    }
    drop(rows);
    page.scan = scan;
}

fn rows<'a>(
    page: &ScreenerPage,
    scan: Option<&'a Scan>,
    markets: &'a [InstrumentId],
) -> Vec<Row<'a>> {
    let Some(scan) = scan else {
        return markets
            .iter()
            .map(|id| Row {
                id,
                result: None,
                passes: None,
                new: false,
            })
            .collect();
    };
    let filtered = !page.config.filters.is_empty();
    let mut rows: Vec<_> = scan
        .rows
        .iter()
        .map(|(id, result)| {
            let passes = result.as_ref().ok().and_then(|o| page.passes(scan, o));
            Row {
                id,
                result: Some(result),
                passes,
                new: passes == Some(true)
                    && page
                        .previous_matches
                        .as_ref()
                        .is_some_and(|previous| !previous.contains(&id.key())),
            }
        })
        .filter(|row| !filtered || page.config.show_all || row.passes == Some(true))
        .collect();
    sort(&mut rows, page, scan);
    rows
}

fn sort(rows: &mut [Row], page: &ScreenerPage, scan: &Scan) {
    let by_symbol = |a: &Row, b: &Row| a.id.symbol.cmp(&b.id.symbol);
    let Some((key, descending)) = &page.config.sort else {
        rows.sort_by(|a, b| {
            // Matches first, then errors last, then by symbol.
            b.passes.cmp(&a.passes).then_with(|| by_symbol(a, b))
        });
        return;
    };
    if *key == SortKey::Symbol {
        rows.sort_by(|a, b| {
            let order = by_symbol(a, b);
            if *descending { order.reverse() } else { order }
        });
        return;
    }
    let value = |row: &Row| {
        row.result
            .and_then(|r| r.as_ref().ok())
            .and_then(|o| sort_value(scan, o, key))
    };
    rows.sort_by(|a, b| {
        let (a_value, b_value) = (value(a), value(b));
        let order = match (a_value, b_value) {
            (Some(x), Some(y)) if *descending => y.total_cmp(&x),
            (Some(x), Some(y)) => x.total_cmp(&y),
            // Missing values sort last in either direction.
            _ => b_value.is_some().cmp(&a_value.is_some()),
        };
        order.then_with(|| by_symbol(a, b))
    });
}

fn table(ui: &mut Ui, page: &mut ScreenerPage, scan: Option<&Scan>, rows: &[Row]) {
    let outputs: Vec<Output> = page.shown_outputs().into_iter().cloned().collect();
    let height = ui.available_height();
    let mut open = None;
    let mut sort_click = None;
    egui::ScrollArea::horizontal()
        .id_salt("screener-table-scroll")
        .show(ui, |ui| {
            let mut builder = TableBuilder::new(ui)
                .id_salt("screener-table")
                .striped(false)
                .sense(Sense::click())
                .resizable(false)
                .min_scrolled_height(0.0)
                .max_scroll_height(height - HEADER_HEIGHT)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(210.0).at_least(150.0).clip(true));
            for (_, _, width) in &MARKET {
                builder = builder.column(Column::initial(*width).at_least(56.0).clip(true));
            }
            builder = builder.column(Column::exact(96.0));
            for _ in &outputs {
                builder = builder.column(Column::initial(112.0).at_least(64.0).clip(true));
            }
            builder
                .header(HEADER_HEIGHT, |mut header| {
                    header.col(|ui| {
                        if header_cell(ui, page, &SortKey::Symbol, "Symbol", false) {
                            sort_click = Some(SortKey::Symbol);
                        }
                    });
                    for (key, title, _) in &MARKET {
                        header.col(|ui| {
                            if header_cell(ui, page, key, title, true) {
                                sort_click = Some(key.clone());
                            }
                        });
                    }
                    header.col(|ui| {
                        let _ = header_text(ui, "Trend", false, theme::text_secondary());
                        ui.painter().hline(
                            ui.max_rect().x_range(),
                            ui.max_rect().bottom() - 0.5,
                            egui::Stroke::new(1.0, theme::separator()),
                        );
                    });
                    for output in &outputs {
                        header.col(|ui| {
                            let key = SortKey::Output(output.title.clone());
                            let numeric = !output.kind.is_boolean();
                            if header_cell(ui, page, &key, &output.title, numeric) {
                                sort_click = Some(key);
                            }
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, rows.len(), |mut table_row| {
                        let row = &rows[table_row.index()];
                        let observation = row.result.and_then(|r| r.as_ref().ok());
                        let dim = row.passes == Some(false);
                        table_row.col(|ui| symbol_cell(ui, row, observation));
                        let error = row.result.and_then(|r| r.as_ref().err());
                        market_cells(&mut table_row, observation, error, dim);
                        for output in &outputs {
                            table_row.col(|ui| {
                                let pair = match (scan, observation) {
                                    (Some(scan), Some(o)) => lookup(scan, o, &output.title),
                                    _ => None,
                                };
                                output_cell(
                                    ui,
                                    output,
                                    pair.and_then(|[_, v]| v),
                                    observation.is_some(),
                                    dim,
                                );
                            });
                        }
                        let response = table_row.response();
                        if page.opens_charts && response.clicked() {
                            open = Some(row.id.clone());
                        }
                        row_menu(&response, row.id, page.opens_charts, &mut open);
                    });
                });
        });
    if let Some(id) = open {
        page.open_chart = Some(id);
    }
    if let Some(key) = sort_click {
        page.config.sort = match page.config.sort.take() {
            Some((current, descending)) if current == key => Some((key, !descending)),
            // Names read A to Z first; numbers highest first.
            _ => Some((key.clone(), key != SortKey::Symbol)),
        };
    }
}

/// A row's right-click menu.
fn row_menu(
    response: &egui::Response,
    id: &InstrumentId,
    opens_charts: bool,
    open: &mut Option<InstrumentId>,
) {
    kit::context_popup(response).show(|ui| {
        kit::menu_scope(ui, 0.0);
        kit::menu_fit(ui, &["Open chart in a new tab", "Copy symbol"]);
        if opens_charts
            && kit::menu_item(ui, Icon::ChartLine, "Open chart in a new tab", true, false)
        {
            *open = Some(id.clone());
            ui.close();
        }
        if kit::menu_item(ui, Icon::CopyDoc, "Copy symbol", true, false) {
            ui.ctx().copy_text(id.symbol.clone());
            ui.close();
        }
    });
}

/// A sortable heading. Returns whether it was clicked.
fn header_cell(
    ui: &mut Ui,
    page: &ScreenerPage,
    key: &SortKey,
    title: &str,
    numeric: bool,
) -> bool {
    let rect = ui.max_rect();
    let response = ui.interact(rect, ui.id().with(("sort", title)), Sense::click());
    let sorted = page
        .config
        .sort
        .as_ref()
        .filter(|(k, _)| k == key)
        .map(|(_, descending)| *descending);
    let color = if sorted.is_some() || response.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    let arrow = sorted.map(|d| if d { Icon::ArrowDown } else { Icon::ArrowUp });
    let width = header_text(ui, title, numeric, color);
    if let Some(icon) = arrow {
        // Beside the title, on the side away from the column's edge.
        let x = if numeric {
            rect.right() - 10.0 - width - 10.0
        } else {
            (rect.left() + 10.0 + width + 10.0).min(rect.right() - 8.0)
        };
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(x, rect.center().y), vec2(10.0, 10.0)),
            icon,
            color,
        );
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0, theme::separator()),
    );
    response.on_hover_text(format!("Sort by {title}")).clicked()
}

/// Paints a heading's title and returns its width.
fn header_text(ui: &Ui, title: &str, numeric: bool, color: Color32) -> f32 {
    let rect = ui.max_rect();
    let galley = kit::galley(ui, title, size::CALLOUT, MEDIUM, color, rect.width() - 38.0);
    let width = galley.size().x;
    let x = if numeric {
        rect.right() - 10.0 - galley.size().x
    } else {
        rect.left() + 10.0
    };
    ui.painter().galley(
        pos2(x, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    width
}

/// Logo, ticker and the exchange and provider under it.
fn symbol_cell(ui: &mut Ui, row: &Row, observation: Option<&Observation>) {
    let rect = ui.max_rect();
    let id = row.id;
    let logo = Rect::from_center_size(
        pos2(rect.left() + 10.0 + LOGO / 2.0, rect.center().y),
        vec2(LOGO, LOGO),
    );
    kit::ticker_icon(ui, logo, &id.symbol, id.source);
    let (exchange, ticker) = match id.symbol.split_once(':') {
        Some((exchange, ticker)) if id.source.is_indian_market() => (Some(exchange), ticker),
        _ => (None, id.symbol.as_str()),
    };
    let left = logo.right() + 10.0;
    let width = rect.right() - left - 6.0;
    let name = kit::galley(
        ui,
        ticker,
        size::BODY,
        SEMIBOLD,
        theme::text_primary(),
        width,
    );
    let caption = match exchange {
        Some(exchange) => format!("{exchange} · {}", id.source.display_name()),
        None => id.source.display_name().to_owned(),
    };
    let caption = kit::galley(
        ui,
        &caption,
        size::CAPTION,
        REGULAR,
        theme::text_secondary(),
        width,
    );
    let top = rect.center().y - (name.size().y + caption.size().y + 1.0) / 2.0;
    let name_width = name.size().x;
    let painter = ui.painter();
    painter.galley(pos2(left, top), name, theme::text_primary());
    painter.galley(pos2(left, top + 15.0), caption, theme::text_secondary());
    if row.new {
        let chip = kit::galley(
            ui,
            "NEW",
            size::CAPTION - 1.0,
            SEMIBOLD,
            theme::UP,
            f32::INFINITY,
        );
        let chip_rect = Rect::from_min_size(
            pos2(left + name_width + 6.0, top + 1.0),
            chip.size() + vec2(8.0, 2.0),
        );
        if chip_rect.right() < rect.right() {
            painter.rect_filled(chip_rect, 3.0, theme::with_alpha(theme::UP, 0.14));
            painter.galley(chip_rect.min + vec2(4.0, 1.0), chip, theme::UP);
        }
    }
    if let Some(o) = observation {
        let open = crate::format::iso8601(o.bar_open);
        ui.interact(rect, ui.id().with("symbol-tip"), Sense::hover())
            .on_hover_text(format!(
                "{}\nLast closed bar opened {} UTC · {} bars",
                id.key(),
                open[..16].replace('T', " "),
                o.bars
            ));
    }
}

fn market_cells(
    row: &mut egui_extras::TableRow,
    observation: Option<&Observation>,
    error: Option<&String>,
    dim: bool,
) {
    let ink = if dim {
        theme::text_secondary()
    } else {
        theme::text_primary()
    };
    let Some(o) = observation else {
        for index in 0..5 {
            row.col(|ui| {
                if index == 0
                    && let Some(err) = error
                {
                    let rect = ui.max_rect();
                    let galley = kit::galley(
                        ui,
                        "Unavailable",
                        size::CALLOUT,
                        REGULAR,
                        theme::text_tertiary(),
                        rect.width() - 20.0,
                    );
                    ui.painter().galley(
                        pos2(
                            rect.right() - 10.0 - galley.size().x,
                            rect.center().y - galley.size().y / 2.0,
                        ),
                        galley,
                        theme::text_tertiary(),
                    );
                    ui.interact(rect, ui.id().with("error"), Sense::hover())
                        .on_hover_text(err);
                } else if index < 4 {
                    number(ui, "—", theme::text_tertiary(), REGULAR);
                }
            });
        }
        return;
    };
    let s = &o.snapshot;
    row.col(|ui| number(ui, &format_price(s.close), ink, MEDIUM));
    row.col(|ui| match s.change {
        Some(change) => {
            let color = if change.abs() < 0.005 {
                theme::text_secondary()
            } else if change > 0.0 {
                theme::UP
            } else {
                theme::DOWN
            };
            number(ui, &signed_percent(change), color, MEDIUM);
        }
        None => number(ui, "—", theme::text_tertiary(), REGULAR),
    });
    row.col(|ui| number(ui, &compact_volume(s.volume), ink, REGULAR));
    row.col(|ui| match s.relative_volume {
        Some(rv) => {
            let (color, weight) = if rv >= 2.0 {
                (theme::UP, SEMIBOLD)
            } else {
                (ink, REGULAR)
            };
            number(ui, &format!("{rv:.2}×"), color, weight);
        }
        None => number(ui, "—", theme::text_tertiary(), REGULAR),
    });
    row.col(|ui| {
        let rect = ui.max_rect().shrink2(vec2(10.0, 11.0));
        if s.trail.len() >= 2 {
            sparkline::paint_trail(ui.painter(), rect, Some(&Trend::Ready(s.trail.clone())));
        }
    });
}

fn output_cell(ui: &mut Ui, output: &Output, value: Option<f64>, scanned: bool, dim: bool) {
    if output.kind.is_boolean() {
        let rect = ui.max_rect();
        match value {
            Some(v) if v != 0.0 => {
                let color = if dim {
                    theme::text_secondary()
                } else {
                    theme::UP
                };
                let mark = Rect::from_center_size(
                    pos2(rect.left() + 18.0, rect.center().y),
                    vec2(14.0, 14.0),
                );
                icons::paint(ui.painter(), mark, Icon::CheckCircleFill, color);
                let label = kit::galley(ui, "Yes", size::CALLOUT, MEDIUM, color, f32::INFINITY);
                ui.painter().galley(
                    pos2(mark.right() + 6.0, rect.center().y - label.size().y / 2.0),
                    label,
                    color,
                );
            }
            Some(_) => {
                let label = kit::galley(
                    ui,
                    "No",
                    size::CALLOUT,
                    REGULAR,
                    theme::text_tertiary(),
                    f32::INFINITY,
                );
                ui.painter().galley(
                    pos2(rect.left() + 12.0, rect.center().y - label.size().y / 2.0),
                    label,
                    theme::text_tertiary(),
                );
            }
            None => {
                ui.painter().text(
                    pos2(rect.left() + 12.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    "—",
                    egui::FontId::proportional(size::CALLOUT),
                    theme::text_tertiary(),
                );
            }
        }
        return;
    }
    match value {
        Some(v) => {
            let ink = if dim {
                theme::text_secondary()
            } else {
                theme::text_primary()
            };
            let color = if output.kind == OutputKind::Arrow && v != 0.0 {
                if v > 0.0 { theme::UP } else { theme::DOWN }
            } else {
                ink
            };
            number(ui, &format_value(v), color, REGULAR);
        }
        None => {
            number(ui, "—", theme::text_tertiary(), REGULAR);
            if scanned {
                ui.interact(ui.max_rect(), ui.id().with("na"), Sense::hover())
                    .on_hover_text("No value on the latest closed bar");
            }
        }
    }
}

/// Right-aligned figures.
fn number(ui: &Ui, text: &str, color: Color32, weight: f32) {
    let rect = ui.max_rect();
    let galley = kit::digits(ui, text, size::BODY, weight, color, rect.width() - 16.0);
    ui.painter().galley(
        pos2(
            rect.right() - 10.0 - galley.size().x,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
}

/// The rows as the table shows them, ready for CSV: raw figures, full precision.
pub(super) fn export_rows(page: &ScreenerPage, scan: &Scan) -> (Vec<String>, Vec<Vec<String>>) {
    let outputs: Vec<Output> = page.outputs().to_vec();
    let mut header: Vec<String> = [
        "Symbol",
        "Provider",
        "Bar open (UTC)",
        "Price",
        "Change %",
        "Volume",
        "Relative volume",
    ]
    .map(str::to_owned)
    .to_vec();
    header.extend(outputs.iter().map(|o| o.title.clone()));
    header.push("Matches filters".into());
    let markets: Vec<InstrumentId> = Vec::new();
    let rows = rows(page, Some(scan), &markets);
    let optional = |v: Option<f64>| v.map_or_else(String::new, |v| v.to_string());
    let body = rows
        .iter()
        .map(|row| {
            let mut line = vec![
                row.id.symbol.clone(),
                row.id.source.display_name().to_owned(),
            ];
            match row.result {
                Some(Ok(o)) => {
                    let s = &o.snapshot;
                    line.push(crate::format::iso8601(o.bar_open));
                    line.push(s.close.to_string());
                    line.push(optional(s.change));
                    line.push(s.volume.to_string());
                    line.push(optional(s.relative_volume));
                    for output in &outputs {
                        line.push(optional(
                            lookup(scan, o, &output.title).and_then(|[_, v]| v),
                        ));
                    }
                }
                Some(Err(err)) => {
                    line.push(format!("Unavailable: {err}"));
                    line.extend(std::iter::repeat_n(String::new(), 4 + outputs.len()));
                }
                None => line.extend(std::iter::repeat_n(String::new(), 5 + outputs.len())),
            }
            line.push(match row.passes {
                Some(true) => "Yes".into(),
                Some(false) => "No".into(),
                None => String::new(),
            });
            line
        })
        .collect();
    (header, body)
}
