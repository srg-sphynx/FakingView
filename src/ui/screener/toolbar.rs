//! The screener's bar: what is screened (symbols), with what (indicator, timeframe, inputs), what
//! the table shows (columns) and where results go (export). Menus hand back [`Change`]s.

use super::{Change, EditorScript, Panel, ScreenerPage};
use crate::model::Timeframe;
use crate::model::pine::bundled;
use crate::model::pine::script::ScriptType;
use crate::model::screener::config::{IndicatorRef, ListRef};
use crate::model::screener::{preset, universe};
use crate::pine_studio::inputs;
use crate::ui::icons::Icon;
use crate::ui::kit::bar::{self, Button, Item};
use crate::ui::kit::popover::{self, Placement};
use crate::ui::kit::{self, SEMIBOLD, header_controls};
use crate::ui::theme;
use eframe::egui::{self, Response, Ui};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Menu {
    List,
    Indicator,
    Timeframe,
    Inputs,
    Columns,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Click {
    Search,
    Export,
}

/// The intervals a screen runs on, as on TradingView.
pub(super) const TIMEFRAMES: [Timeframe; 9] = [
    Timeframe::MINUTE_1,
    Timeframe::MINUTE_5,
    Timeframe::MINUTE_15,
    Timeframe::MINUTE_30,
    Timeframe::HOUR_1,
    Timeframe::HOUR_4,
    Timeframe::DAY_1,
    Timeframe::WEEK_1,
    Timeframe::MONTH_1,
];
/// History lengths offered.
const DEPTHS: [usize; 4] = [120, 300, 500, 1000];

pub(super) fn list_label(page: &ScreenerPage) -> String {
    match &page.config.list {
        ListRef::Universe { id, source } => universe::find(id).map_or_else(String::new, |u| {
            if u.sources().len() > 1 {
                format!("{} · {}", u.name, source.display_name())
            } else {
                u.name.to_owned()
            }
        }),
        ListRef::Watchlist(name) => name.clone(),
        ListRef::Custom => "Custom list".into(),
    }
}

pub(super) fn show(
    ui: &mut Ui,
    page: &mut ScreenerPage,
    editor: Option<&EditorScript>,
) -> Vec<Change> {
    let count = page.markets().len();
    let has_inputs = matches!(&page.schema, Some(Ok(s)) if !s.inputs.inputs.is_empty())
        && !matches!(page.config.indicator, IndicatorRef::Editor);
    let has_results = page.scan.as_ref().is_some_and(|s| !s.rows.is_empty());
    if !has_inputs && page.panel == Some(Panel::Inputs) {
        page.panel = None;
    }

    let mut list = Button::new("list", "Symbols to screen")
        .icon(Icon::List)
        .label(list_label(page))
        .chevron()
        .with_menu(Menu::List);
    list.suffix = Some(count.to_string());
    list.keep_label = true;
    list.weight = SEMIBOLD;
    let mut indicator = Button::new("indicator", "Indicator to screen with")
        .icon(Icon::Waveform)
        .label(page.indicator_label(editor))
        .chevron()
        .with_menu(Menu::Indicator);
    indicator.keep_label = true;
    let mut timeframe = Button::new("timeframe", "Timeframe")
        .label(page.config.timeframe.label())
        .chevron()
        .with_menu(Menu::Timeframe);
    timeframe.keep_label = true;
    timeframe.weight = SEMIBOLD;
    timeframe.suffix = Some(format!("{} bars", page.config.depth));
    timeframe.access = Some(format!(
        "Timeframe: {}, {} bars. Choose another",
        page.config.timeframe.description(),
        page.config.depth
    ));
    let inputs = Button::new("inputs", "Indicator inputs")
        .icon(Icon::Sliders)
        .label("Inputs")
        .enabled(has_inputs)
        .with_menu(Menu::Inputs);
    let columns = Button::new("columns", "Choose the indicator columns")
        .icon(Icon::SplitColumns)
        .label("Columns")
        .enabled(!page.outputs().is_empty())
        .with_menu(Menu::Columns);
    let left = vec![
        Item::Button(list),
        Item::Separator,
        Item::Button(indicator),
        Item::Separator,
        Item::Button(timeframe),
        Item::Separator,
        Item::Button(inputs),
        Item::Button(columns),
    ];
    let mut right = Vec::new();
    if page.opens_charts {
        right.push(Item::Button(
            Button::new(
                "search",
                crate::ui::shortcut::SYMBOL_SEARCH.hint("Search and add a symbol"),
            )
            .icon(Icon::Magnifier)
            .label("Add symbol")
            .on_click(Click::Search),
        ));
    }
    right.push(Item::Button(
        Button::new("export", "Export the results as CSV")
            .icon(Icon::Download)
            .label("Export")
            .enabled(has_results)
            .busy(page.exporting.is_some())
            .on_click(Click::Export),
    ));

    let mut changes = Vec::new();
    let clicks = bar::show(ui, &left, &right, |ui, menu, response, _| match menu {
        Menu::List => list_menu(ui, response, page, &mut changes),
        Menu::Indicator => indicator_menu(ui, response, page, editor, &mut changes),
        Menu::Timeframe => timeframe_menu(ui, response, page, &mut changes),
        Menu::Inputs => inputs_panel(ui, response, page, &mut changes),
        Menu::Columns => columns_menu(ui, response, page, &mut changes),
    });
    for click in clicks {
        changes.push(match click {
            Click::Search => Change::Search,
            Click::Export => Change::Export,
        });
    }
    changes
}

fn list_menu(ui: &mut Ui, response: &Response, page: &mut ScreenerPage, out: &mut Vec<Change>) {
    let current = &page.config.list.clone();
    let mut labels: Vec<String> = universe::ALL
        .iter()
        .map(|u| format!("{} · {}", u.name, u.len()))
        .collect();
    labels.extend(
        page.watchlists
            .iter()
            .map(|(n, ids)| format!("{n} · {}", ids.len())),
    );
    labels.push("Edit custom list…".into());
    let custom_id = egui::Id::new("screener-custom-list");
    let edit = kit::fitted_menu(ui, response, egui::RectAlign::BOTTOM_START, &labels, |ui| {
        kit::menu_heading(ui, "Lists");
        for u in &universe::ALL {
            let selected = matches!(current, ListRef::Universe { id, .. } if id == u.id);
            let source = match current {
                ListRef::Universe { source, .. } if u.sources().contains(source) => *source,
                _ => u.sources()[0],
            };
            let label = format!("{} · {}", u.name, u.len());
            let row = kit::menu_row(
                ui,
                kit::MenuRow {
                    current: selected,
                    ..kit::MenuRow::new(&label)
                },
            )
            .on_hover_text(u.detail);
            if row.clicked() {
                out.push(Change::List(ListRef::Universe {
                    id: u.id.into(),
                    source,
                }));
                ui.close();
            }
        }
        if let ListRef::Universe { id, source } = current
            && let Some(u) = universe::find(id)
            && u.sources().len() > 1
        {
            header_controls::separator(ui);
            kit::menu_heading(ui, "Data from");
            for candidate in u.sources() {
                if header_controls::choice(ui, candidate.display_name(), candidate == source) {
                    out.push(Change::List(ListRef::Universe {
                        id: u.id.into(),
                        source: *candidate,
                    }));
                }
            }
        }
        if !page.watchlists.is_empty() {
            header_controls::separator(ui);
            kit::menu_heading(ui, "Watchlists");
            for (name, ids) in &page.watchlists {
                let selected = matches!(current, ListRef::Watchlist(n) if n == name);
                if header_controls::choice(ui, &format!("{name} · {}", ids.len()), selected) {
                    out.push(Change::List(ListRef::Watchlist(name.clone())));
                }
            }
        }
        if let Some(err) = &page.list_error {
            kit::menu_heading(ui, err);
        }
        header_controls::separator(ui);
        if !page.config.custom.is_empty() {
            let label = format!("Custom list · {}", page.config.custom.len());
            if header_controls::choice(ui, &label, matches!(current, ListRef::Custom)) {
                out.push(Change::List(ListRef::Custom));
            }
        }
        if page.opens_charts && header_controls::action(ui, Icon::Magnifier, "Add symbol…") {
            out.push(Change::Search);
        }
        if header_controls::action(ui, Icon::Pencil, "Edit custom list…") {
            egui::Popup::open_id(ui.ctx(), custom_id);
            true
        } else {
            false
        }
    });
    if edit == Some(true) {
        page.custom_text = page
            .markets()
            .iter()
            .map(|m| format!("{}:{}", m.source.watchlist_slug(), m.symbol))
            .collect::<Vec<_>>()
            .join("\n");
    }
    custom_list_editor(response, custom_id, page, out);
}

/// A popover for typing or pasting symbols, one per line or comma-separated.
fn custom_list_editor(
    response: &Response,
    id: egui::Id,
    page: &mut ScreenerPage,
    out: &mut Vec<Change>,
) {
    egui::Popup::from_response(response)
        .id(id)
        .open_memory(None)
        .frame(kit::menu_frame())
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::BOTTOM_START)
        .gap(4.0)
        .width(380.0)
        .show(|ui| {
            ui.set_width(360.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(kit::text("Custom list", kit::size::HEADLINE, SEMIBOLD, theme::text_primary()));
            ui.label(kit::text(
                "One symbol per line or comma-separated. Prefix a provider to pick the feed: INDMONEY:NSE:TCS, KITE:NSE:INFY, NASDAQ:AAPL, BINANCE:BTCUSDT.",
                kit::size::CALLOUT,
                kit::REGULAR,
                theme::text_secondary(),
            ));
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut page.custom_text)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("NSE:RELIANCE\nNSE:TCS\nBINANCE:BTCUSDT"),
                );
            });
            let parsed = crate::host::pine::screener::markets(&page.custom_text);
            ui.horizontal(|ui| {
                match &parsed {
                    Ok(ids) => ui.label(kit::text(
                        format!("{} symbols", ids.len()),
                        kit::size::CALLOUT,
                        kit::REGULAR,
                        theme::text_secondary(),
                    )),
                    Err(err) => ui.label(kit::text(
                        err,
                        kit::size::CALLOUT,
                        kit::REGULAR,
                        theme::DOWN,
                    )),
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::sheet_button(ui, "Use list", true, parsed.is_ok()).clicked() {
                        out.push(Change::EditCustom(page.custom_text.clone()));
                        ui.close();
                    }
                    if kit::sheet_button(ui, "Cancel", false, true).clicked() {
                        ui.close();
                    }
                });
            });
        });
}

fn indicator_menu(
    ui: &mut Ui,
    response: &Response,
    page: &ScreenerPage,
    editor: Option<&EditorScript>,
    out: &mut Vec<Change>,
) {
    let open = response.clicked()
        || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(response));
    if !open {
        return;
    }
    // Read only while the menu is open: the script list rescans a folder.
    let scripts = crate::ui::pine::script_catalog::scripts(ui.ctx());
    let saved: Vec<_> = scripts
        .iter()
        .filter(|s| s.script_type == ScriptType::Indicator)
        .collect();
    let mut labels: Vec<String> = preset::ALL.iter().map(|p| p.name.to_owned()).collect();
    labels.extend(bundled::ALL.iter().map(|b| b.name.to_owned()));
    labels.extend(saved.iter().map(|s| s.name.clone()));
    if let Some(editor) = editor {
        labels.push(format!("Editor · {}", editor.name));
    }
    let current = &page.config.indicator;
    kit::fitted_menu(ui, response, egui::RectAlign::BOTTOM_START, &labels, |ui| {
        egui::ScrollArea::vertical()
            .max_height(kit::MENU_MAX_HEIGHT)
            .show(ui, |ui| {
                if let Some(editor) = editor {
                    kit::menu_heading(ui, "Pine Studio");
                    let label = format!("Editor · {}", editor.name);
                    if header_controls::choice(ui, &label, *current == IndicatorRef::Editor) {
                        out.push(Change::Indicator(IndicatorRef::Editor, None));
                    }
                    header_controls::separator(ui);
                }
                let mut category = "";
                for p in &preset::ALL {
                    if p.category != category {
                        category = p.category;
                        kit::menu_heading(ui, &format!("Screens · {category}"));
                    }
                    let selected = matches!(current, IndicatorRef::Preset(id) if id == p.id);
                    let row = kit::menu_row(
                        ui,
                        kit::MenuRow {
                            current: selected,
                            ..kit::MenuRow::new(p.name)
                        },
                    )
                    .on_hover_text(p.summary);
                    if row.clicked() {
                        out.push(Change::Preset(p.id));
                        ui.close();
                    }
                }
                header_controls::separator(ui);
                kit::menu_heading(ui, "Built-in indicators");
                for b in &bundled::ALL {
                    let selected = matches!(current, IndicatorRef::Bundled(id) if id == b.id);
                    if header_controls::choice(ui, b.name, selected) {
                        out.push(Change::Indicator(IndicatorRef::Bundled(b.id.into()), None));
                    }
                }
                if !saved.is_empty() {
                    header_controls::separator(ui);
                    kit::menu_heading(ui, "My scripts");
                    for s in &saved {
                        let selected =
                            matches!(current, IndicatorRef::Saved { id, .. } if id == s.id.as_str());
                        if header_controls::choice(ui, &s.name, selected) {
                            out.push(Change::Indicator(
                                IndicatorRef::Saved {
                                    id: s.id.as_str().to_owned(),
                                    name: s.name.clone(),
                                },
                                Some(s.source.clone()),
                            ));
                        }
                    }
                }
            });
    });
}

fn timeframe_menu(ui: &mut Ui, response: &Response, page: &ScreenerPage, out: &mut Vec<Change>) {
    let mut labels: Vec<String> = TIMEFRAMES.iter().map(|t| t.description()).collect();
    labels.extend(DEPTHS.iter().map(|d| format!("{d} bars")));
    kit::fitted_menu(ui, response, egui::RectAlign::BOTTOM_START, &labels, |ui| {
        kit::menu_heading(ui, "Timeframe");
        for timeframe in TIMEFRAMES {
            let current = timeframe == page.config.timeframe;
            if header_controls::choice(ui, &timeframe.description(), current) {
                out.push(Change::Timeframe(timeframe));
            }
        }
        header_controls::separator(ui);
        kit::menu_heading(ui, "History");
        for depth in DEPTHS {
            let current = depth == page.config.depth;
            if header_controls::choice(ui, &format!("{depth} bars"), current) {
                out.push(Change::Depth(depth));
            }
        }
    });
}

/// The Inputs popover. A popover rather than a menu: an input may be a dropdown, and egui keeps
/// one popup open at a time.
fn inputs_panel(ui: &Ui, response: &Response, page: &mut ScreenerPage, out: &mut Vec<Change>) {
    if response.clicked() {
        page.toggle_panel(Panel::Inputs);
    }
    if page.panel != Some(Panel::Inputs) {
        return;
    }
    let Some(Ok(schema)) = &page.schema else {
        return;
    };
    let overrides = &page.overrides;
    let dismissed = popover::show_placed(
        ui.ctx(),
        egui::Id::new("screener-inputs"),
        response.rect,
        Placement::Start,
        372.0,
        14,
        true,
        |ui| {
            ui.horizontal(|ui| {
                ui.label(kit::text(
                    "Inputs",
                    kit::size::HEADLINE,
                    SEMIBOLD,
                    theme::text_primary(),
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::push_button(ui, None, "Reset", !overrides.is_empty()).clicked() {
                        out.push(Change::ResetInputs);
                    }
                });
            });
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    for edit in inputs::cards(ui, &schema.inputs, overrides) {
                        out.push(Change::Input(edit));
                    }
                });
        },
    );
    if dismissed {
        page.panel = None;
    }
}

fn columns_menu(ui: &mut Ui, response: &Response, page: &ScreenerPage, out: &mut Vec<Change>) {
    let shown: Vec<_> = page
        .shown_outputs()
        .iter()
        .map(|o| o.title.clone())
        .collect();
    let labels: Vec<&str> = page.outputs().iter().map(|o| o.title.as_str()).collect();
    kit::fitted_menu(ui, response, egui::RectAlign::BOTTOM_START, &labels, |ui| {
        kit::menu_heading(ui, "Indicator columns");
        for output in page.outputs() {
            let row = kit::menu_row(
                ui,
                kit::MenuRow {
                    checked: shown.contains(&output.title),
                    ..kit::MenuRow::new(&output.title)
                },
            );
            // A toggle: the menu stays open.
            if row.clicked() {
                out.push(Change::ToggleColumn(output.title.clone()));
            }
        }
    });
}
