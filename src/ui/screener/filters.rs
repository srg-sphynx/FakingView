//! The filter strip: one pill per filter ("RSI within 60 – 80"), each opening an editor, an
//! "Add filter" pill listing the indicator's outputs, and the Scan button at the far end.

use super::{EditorScript, Output, Panel, ScreenerPage, default_filter};
use crate::model::screener::filter::{Filter, Operand, Operator};
use crate::ui::icons::{self, Icon};
use crate::ui::kit::popover::{self, Placement};
use crate::ui::kit::{self, MEDIUM, REGULAR, SEMIBOLD, size};
use crate::ui::theme;
use eframe::egui::{self, Id, Rect, Response, Sense, Ui, pos2, vec2};

const PILL_HEIGHT: f32 = 28.0;
const SCAN_WIDTH: f32 = 112.0;
/// The filter editor's content width and padding.
const EDITOR_WIDTH: f32 = 300.0;
const EDITOR_PADDING: i8 = 14;

/// What the filter editor asked for this frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Open,
    Close,
    Remove,
}

fn pill_id(index: usize) -> Id {
    Id::new(("screener-filter", index))
}

/// Draws the strip. Returns whether Scan was pressed.
pub(super) fn strip(ui: &mut Ui, page: &mut ScreenerPage, editor: Option<&EditorScript>) -> bool {
    let busy = page.busy();
    let ready = page.indicator(editor).is_some() && matches!(page.schema, Some(Ok(_)));
    let mut scan = false;
    ui.horizontal_top(|ui| {
        let width = (ui.available_width() - SCAN_WIDTH - 12.0).max(120.0);
        ui.allocate_ui(vec2(width, PILL_HEIGHT), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                pills(ui, page);
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if busy {
                // Cancel takes the Scan button's place: a double or repeated click on Scan must
                // not stop the scan it just started.
                let ready = page.cancel_ready(ui.input(|i| i.time));
                let response = kit::neutral_button(ui, "Cancel", false, true, false, SCAN_WIDTH);
                if ready && response.clicked() {
                    page.cancel();
                }
            } else {
                let stale = page.stale(editor);
                let label = if stale || page.scan.is_some() {
                    "Rescan"
                } else {
                    "Scan"
                };
                let response = kit::neutral_button(ui, label, true, ready, false, SCAN_WIDTH)
                    .on_hover_text("Scan every symbol (⌘↩)");
                scan = response.clicked();
            }
        });
    });
    scan
}

fn pills(ui: &mut Ui, page: &mut ScreenerPage) {
    let outputs: Vec<Output> = page.outputs().to_vec();
    let mut remove = None;
    for index in 0..page.config.filters.len() {
        let filter = &page.config.filters[index];
        let known = outputs.iter().any(|o| o.title == filter.output);
        let (response, removed) = pill(ui, pill_id(index), &filter.summary(), known);
        if removed {
            remove = Some(index);
            continue;
        }
        if !known {
            response
                .on_hover_text("This output is not in the indicator: the filter matches nothing.");
            continue;
        }
        if response.clicked() {
            page.toggle_panel(Panel::Filter(index));
        }
        if page.panel == Some(Panel::Filter(index)) {
            match editor(
                ui.ctx(),
                response.rect,
                &mut page.config.filters[index],
                &outputs,
            ) {
                Edit::Open => {}
                Edit::Close => page.panel = None,
                Edit::Remove => remove = Some(index),
            }
        }
    }
    if let Some(index) = remove {
        page.config.filters.remove(index);
        page.panel = None;
    }
    add_filter(ui, page, &outputs);
}

/// A rounded capsule with the filter's text and a remove mark. Returns its response and whether
/// the mark was clicked.
fn pill(ui: &mut Ui, id: Id, text: &str, known: bool) -> (Response, bool) {
    let color = if known {
        theme::text_primary()
    } else {
        theme::text_tertiary()
    };
    let label = kit::galley(ui, text, size::BODY, MEDIUM, color, 360.0);
    let size = vec2(12.0 + label.size().x + 8.0 + 14.0 + 8.0, PILL_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let close =
        Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(18.0, 18.0));
    let close_response = ui.interact(close, id.with("remove"), Sense::click());
    let response = ui.interact(rect, id, Sense::click());
    let response = crate::ui::accessibility::label(response, text);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let hovered = response.hovered() || open;
    let painter = ui.painter();
    painter.rect(
        rect,
        PILL_HEIGHT / 2.0,
        theme::selected_tint(hovered),
        egui::Stroke::new(1.0, theme::card_border(hovered)),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        pos2(rect.left() + 12.0, rect.center().y - label.size().y / 2.0),
        label,
        color,
    );
    let mark = if close_response.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    icons::paint(painter, close.shrink(5.0), Icon::Xmark, mark);
    let close_response = close_response.on_hover_text("Remove filter");
    (response, close_response.clicked())
}

fn add_filter(ui: &mut Ui, page: &mut ScreenerPage, outputs: &[Output]) {
    let text = if page.config.filters.is_empty() {
        "Add filter"
    } else {
        "Filter"
    };
    let label = kit::galley(
        ui,
        text,
        size::BODY,
        MEDIUM,
        theme::text_secondary(),
        f32::INFINITY,
    );
    let size = vec2(10.0 + 12.0 + 6.0 + label.size().x + 12.0, PILL_HEIGHT);
    let enabled = !outputs.is_empty();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let response = crate::ui::accessibility::label(response, "Add filter");
    let hovered = enabled && response.hovered();
    let painter = ui.painter();
    painter.rect_stroke(
        rect,
        PILL_HEIGHT / 2.0,
        egui::Stroke::new(1.0, theme::card_border(hovered)),
        egui::StrokeKind::Inside,
    );
    let ink = if hovered {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    icons::paint(
        painter,
        Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(12.0, 12.0)),
        Icon::Plus,
        ink,
    );
    painter.galley(
        pos2(rect.left() + 28.0, rect.center().y - label.size().y / 2.0),
        label,
        ink,
    );
    let labels: Vec<&str> = outputs.iter().map(|o| o.title.as_str()).collect();
    kit::fitted_menu(
        ui,
        &response,
        egui::RectAlign::BOTTOM_START,
        &labels,
        |ui| {
            kit::menu_heading(ui, "Filter on");
            for output in outputs {
                let icon = if output.kind.is_boolean() {
                    Icon::CheckCircle
                } else {
                    Icon::ChartLine
                };
                if kit::menu_item(ui, icon, &output.title, true, false) {
                    let index = page.config.filters.len();
                    page.config.filters.push(default_filter(output));
                    // Open the new filter's editor at once.
                    page.panel = Some(Panel::Filter(index));
                    ui.close();
                }
            }
        },
    );
}

/// The editor a pill opens: which output, the condition and its operands. Edits apply at once.
/// A popover pointing at the pill, so the pickers inside it can open their menus.
fn editor(ctx: &egui::Context, anchor: Rect, filter: &mut Filter, outputs: &[Output]) -> Edit {
    let mut action = Edit::Open;
    let width = EDITOR_WIDTH + 2.0 * f32::from(EDITOR_PADDING) + 2.0;
    let dismissed = popover::show_placed(
        ctx,
        Id::new("screener-filter-editor"),
        anchor,
        Placement::Start,
        width,
        EDITOR_PADDING,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            {
                let field = EDITOR_WIDTH;
                caption(ui, "Output");
                let titles: Vec<String> = outputs.iter().map(|o| o.title.clone()).collect();
                let current = titles.iter().position(|t| *t == filter.output).unwrap_or(0);
                if let Some(i) = kit::menu_picker(ui, field, &titles, current, true) {
                    let previous_boolean = kind_is_boolean(outputs, &filter.output);
                    filter.output.clone_from(&titles[i]);
                    if previous_boolean != outputs[i].kind.is_boolean() {
                        *filter = super::default_filter(&outputs[i]);
                    }
                }
                caption(ui, "Condition");
                let operators: &[Operator] = if kind_is_boolean(outputs, &filter.output) {
                    &Operator::CONDITION
                } else {
                    &Operator::NUMERIC
                };
                let labels: Vec<String> = operators.iter().map(|o| o.label().to_owned()).collect();
                let current = operators
                    .iter()
                    .position(|o| *o == filter.operator)
                    .unwrap_or(0);
                if let Some(i) = kit::menu_picker(ui, field, &labels, current, true) {
                    let was_range = filter.operator.operands() == 2;
                    filter.operator = operators[i];
                    if filter.operator.operands() == 2
                        && !was_range
                        && let Operand::Value(low) = filter.first
                    {
                        filter.second = Operand::Value(low + low.abs().max(1.0));
                    }
                }
                let others: Vec<String> = outputs
                    .iter()
                    .filter(|o| o.title != filter.output && !o.kind.is_boolean())
                    .map(|o| o.title.clone())
                    .collect();
                match filter.operator.operands() {
                    1 => {
                        caption(ui, "Value");
                        operand(ui, Id::new("first"), &mut filter.first, &others, field);
                    }
                    2 => {
                        caption(
                            ui,
                            if filter.operator.reads_previous_bar() {
                                "Channel from"
                            } else {
                                "From"
                            },
                        );
                        operand(ui, Id::new("first"), &mut filter.first, &others, field);
                        caption(ui, "To");
                        operand(ui, Id::new("second"), &mut filter.second, &others, field);
                    }
                    _ => {}
                }
                if filter.operator.reads_previous_bar() {
                    ui.label(kit::text(
                        "Compares the latest closed bar with the one before it.",
                        size::CAPTION,
                        REGULAR,
                        theme::text_secondary(),
                    ));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if kit::destructive_button(ui, "Remove").clicked() {
                        action = Edit::Remove;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::sheet_button(ui, "Done", true, true).clicked() {
                            action = Edit::Close;
                        }
                    });
                });
            }
        },
    );
    if dismissed && action == Edit::Open {
        Edit::Close
    } else {
        action
    }
}

fn kind_is_boolean(outputs: &[Output], title: &str) -> bool {
    outputs
        .iter()
        .find(|o| o.title == title)
        .is_some_and(|o| o.kind.is_boolean())
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(kit::text(
        text,
        size::CAPTION,
        SEMIBOLD,
        theme::text_secondary(),
    ));
}

/// A number, or another output when the indicator has one to compare with.
fn operand(ui: &mut Ui, id: Id, operand: &mut Operand, others: &[String], width: f32) {
    ui.horizontal(|ui| {
        let mut against_output = matches!(operand, Operand::Output(_));
        if !others.is_empty() {
            let before = against_output;
            kit::segmented(
                ui,
                id.with("mode"),
                &[(false, "Number"), (true, "Output")],
                &mut against_output,
            );
            if before != against_output {
                *operand = if against_output {
                    Operand::Output(others[0].clone())
                } else {
                    Operand::Value(0.0)
                };
            }
        }
        let rest = (width - ui.min_rect().width() - 8.0).max(90.0);
        match operand {
            Operand::Value(value) => {
                let speed = (value.abs() * 0.01).max(0.01);
                ui.add_sized(
                    vec2(rest, 24.0),
                    egui::DragValue::new(value).speed(speed).max_decimals(6),
                );
            }
            Operand::Output(title) => {
                let current = others.iter().position(|o| o == title).unwrap_or(usize::MAX);
                if let Some(i) = kit::menu_picker_hinted(ui, rest, others, current, true, title) {
                    title.clone_from(&others[i]);
                }
            }
        }
    });
}
