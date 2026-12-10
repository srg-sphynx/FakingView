//! The line over the results: how far the scan is, how many symbols match, what could not be
//! read, and whether the results still describe the screen. Problems that hit most symbols at once
//! (a provider that is not connected) become one notice instead of a column of errors.

use super::{EditorScript, ScreenerPage};
use crate::host::pine::screener::Scan;
use crate::model::screener::config::IndicatorRef;
use crate::model::screener::preset;
use crate::ui::icons::Icon;
use crate::ui::kit::{self, MEDIUM, REGULAR, SEMIBOLD, loading::LoadingIndicator, size};
use crate::ui::theme;
use eframe::egui::{self, Sense, Ui, pos2, vec2};
use std::collections::HashMap;

/// Whether the table lists every scanned row or only the matches.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Matches,
    All,
}

pub(super) struct Counts {
    pub matches: usize,
    pub failed: usize,
    pub undecided: usize,
}

pub(super) fn counts(page: &ScreenerPage, scan: &Scan) -> Counts {
    let mut counts = Counts {
        matches: 0,
        failed: 0,
        undecided: 0,
    };
    for (_, row) in &scan.rows {
        match row {
            Err(_) => counts.failed += 1,
            Ok(o) => match page.passes(scan, o) {
                Some(true) => counts.matches += 1,
                Some(false) => {}
                None => counts.undecided += 1,
            },
        }
    }
    counts
}

pub(super) fn show(ui: &mut Ui, page: &mut ScreenerPage, editor: Option<&EditorScript>) {
    if let Some(Err(err)) = &page.schema {
        kit::notice_card(
            ui,
            Icon::XmarkOctagonFill,
            theme::DOWN,
            "This indicator can’t be screened",
            Some(err),
            None,
        );
        ui.add_space(8.0);
    }
    if let Some(err) = page.scan_error.clone() {
        kit::notice_card(
            ui,
            Icon::XmarkOctagonFill,
            theme::DOWN,
            "The scan didn’t start",
            Some(&err),
            None,
        );
        ui.add_space(8.0);
    }
    if let Some(scan) = &page.scan
        && let Some((message, count)) = common_failure(scan)
    {
        let source = scan.rows.first().map(|(id, _)| id.source);
        let hint = match source {
            Some(s) if s.is_indian_market() => format!(
                "{message}\nConnect {} in Settings, or choose another data source in the symbols menu. Crypto majors scans without an account.",
                s.display_name()
            ),
            Some(crate::model::DataSource::Alpaca) => format!(
                "{message}\nAdd your Alpaca keys in Settings to scan US stocks. Crypto majors scans without an account."
            ),
            _ => message.clone(),
        };
        kit::notice_card(
            ui,
            Icon::InfoCircle,
            kit::ORANGE,
            &format!("{count} of {} symbols couldn’t be loaded", scan.total),
            Some(&hint),
            None,
        );
        ui.add_space(8.0);
    }
    if page.stale(editor)
        && !page.busy()
        && kit::notice_card(
            ui,
            Icon::Repeat,
            theme::text_secondary(),
            "The screen changed since the last scan",
            Some(
                "The results below are from the previous symbols, indicator, inputs or timeframe.",
            ),
            Some("Rescan"),
        )
    {
        page.start(ui.ctx(), editor);
    }

    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        let indicator = page.indicator_label(editor);
        let timeframe = page.config.timeframe.label();
        let total = page.markets().len();
        match &page.scan {
            Some(scan) if scan.busy() => {
                ui.add(LoadingIndicator::new().size(14.0));
                strong(ui, &format!("Scanning {} of {}", scan.done(), scan.total));
                quiet(ui, &format!("{indicator} · {timeframe}"));
            }
            Some(scan) => {
                let c = counts(page, scan);
                let filtered = !page.config.filters.is_empty();
                let label = if filtered {
                    format!(
                        "{} {}",
                        c.matches,
                        if c.matches == 1 { "match" } else { "matches" }
                    )
                } else {
                    format!("{} symbols", scan.rows.len() - c.failed)
                };
                strong(ui, &label);
                let mut detail = format!("of {} · last closed {timeframe} bar", scan.total);
                if let Some(at) = page.scanned_at {
                    detail.push_str(&format!(" · {}", kit::time_text::compact_text(at)));
                }
                if scan.rows.len() < scan.total {
                    detail.push_str(" · cancelled");
                }
                quiet(ui, &detail);
                if c.failed + c.undecided > 0 {
                    unavailable(ui, page, scan, c.failed + c.undecided);
                }
            }
            None if page.preparing.is_some() => {
                ui.add(LoadingIndicator::new().size(14.0));
                strong(ui, "Preparing the indicator…");
            }
            None => {
                strong(ui, &format!("{total} symbols"));
                quiet(
                    ui,
                    &format!("Scan to run {indicator} on the last closed {timeframe} bar"),
                );
            }
        }
        if let Some((text, error)) = &page.notice {
            let color = if *error {
                theme::DOWN
            } else {
                theme::text_secondary()
            };
            ui.label(kit::text(text, size::CALLOUT, REGULAR, color));
        }
        if page.scan.is_some() && !page.config.filters.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut shown = if page.config.show_all {
                    Shown::All
                } else {
                    Shown::Matches
                };
                kit::segmented(
                    ui,
                    egui::Id::new("screener-shown"),
                    &[(Shown::Matches, "Matches"), (Shown::All, "All rows")],
                    &mut shown,
                );
                page.config.show_all = shown == Shown::All;
            });
        }
    });
    if let IndicatorRef::Preset(id) = &page.config.indicator
        && let Some(preset) = preset::find(id)
    {
        ui.label(kit::text(
            preset.summary,
            size::CALLOUT,
            REGULAR,
            theme::text_secondary(),
        ));
    }
    if let Some(scan) = &page.scan
        && scan.busy()
    {
        progress(ui, scan.done() as f32 / scan.total.max(1) as f32);
    }
}

fn strong(ui: &mut Ui, text: &str) {
    ui.label(kit::text(
        text,
        size::HEADLINE,
        SEMIBOLD,
        theme::text_primary(),
    ));
}

fn quiet(ui: &mut Ui, text: &str) {
    ui.label(kit::text(
        text,
        size::CALLOUT,
        REGULAR,
        theme::text_secondary(),
    ));
}

/// A thin bar across the page, filled to the share of symbols scanned.
fn progress(ui: &mut Ui, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    ui.painter().rect_filled(rect, 1.5, kit::primary(0.08));
    let filled = egui::Rect::from_min_max(
        rect.min,
        pos2(
            rect.left() + rect.width() * fraction.clamp(0.0, 1.0),
            rect.bottom(),
        ),
    );
    ui.painter()
        .rect_filled(filled, 1.5, theme::text_secondary());
}

/// The error most rows share, when it is most of them: one cause, said once.
fn common_failure(scan: &Scan) -> Option<(String, usize)> {
    if scan.busy() {
        return None;
    }
    let mut tally: HashMap<&str, usize> = HashMap::new();
    for (_, row) in &scan.rows {
        if let Err(err) = row {
            *tally.entry(err.as_str()).or_default() += 1;
        }
    }
    let (message, count) = tally.into_iter().max_by_key(|(_, n)| *n)?;
    (count >= 2 && count * 2 >= scan.rows.len()).then(|| (message.to_owned(), count))
}

/// "3 unavailable", opening the list of symbols without a result and why.
fn unavailable(ui: &mut Ui, page: &ScreenerPage, scan: &Scan, count: usize) {
    let text = format!("{count} unavailable");
    let label = kit::galley(
        ui,
        &text,
        size::CALLOUT,
        MEDIUM,
        theme::text_secondary(),
        f32::INFINITY,
    );
    let (rect, response) = ui.allocate_exact_size(label.size() + vec2(4.0, 6.0), Sense::click());
    let response = crate::ui::accessibility::label(response, &text);
    let color = if response.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    let painter = ui.painter();
    painter.galley(pos2(rect.left() + 2.0, rect.top() + 3.0), label, color);
    painter.hline(
        rect.left() + 2.0..=rect.right() - 2.0,
        rect.bottom() - 2.0,
        egui::Stroke::new(1.0, color),
    );
    let response = response.on_hover_text("Symbols without a result, and why");
    kit::menu_popup(&response)
        .align(egui::RectAlign::BOTTOM_START)
        .gap(4.0)
        .width(440.0)
        .show(|ui| {
            ui.set_width(420.0);
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (id, row) in &scan.rows {
                        let reason = match row {
                            Err(err) => err.clone(),
                            Ok(o) if page.passes(scan, o).is_none() => format!(
                                "A filter needs a value this symbol doesn’t have yet ({} bars).",
                                o.bars
                            ),
                            _ => continue,
                        };
                        ui.horizontal_top(|ui| {
                            ui.add_sized(
                                vec2(130.0, 16.0),
                                egui::Label::new(kit::text(
                                    id.symbol.clone(),
                                    size::CALLOUT,
                                    SEMIBOLD,
                                    theme::text_primary(),
                                ))
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(kit::text(
                                    reason,
                                    size::CALLOUT,
                                    REGULAR,
                                    theme::text_secondary(),
                                ))
                                .wrap(),
                            );
                        });
                    }
                });
        });
}
