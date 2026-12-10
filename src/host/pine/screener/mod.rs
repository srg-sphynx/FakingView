//! Historical Pine screens. The compiled script, inputs and cutoff belong to the scan.
//! Each market gets a fresh session and its own provider's candle history.

mod bars;
mod batch;
#[cfg(test)]
mod tests;

pub use batch::{Scan, markets};

use crate::model::screener::{filter::Pair, snapshot::Snapshot};
use crate::model::{ChartKind, InstrumentId, Kline, Timeframe};
use crate::pine::compiler::{
    self,
    program::{CompiledProgram, InputValue, ScriptType, SymbolInfo},
};
use crate::pine::runtime::session::{RunError, Session};
use crate::pine::syntax::{
    ast::{Expression, Literal, Statement},
    traversal,
};
use crate::pine::{DiagnosticSeverity, Limits};
use crate::pine_studio::library::registry::LibraryRegistry;
use std::collections::HashMap;
use std::sync::{Arc, atomic::AtomicBool};

/// Which output call a column reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputKind {
    /// `plot()`: its value.
    Plot,
    /// `plotarrow()`: its value, signed by direction.
    Arrow,
    /// `plotshape()` or `plotchar()`: 1 on a bar it marks, 0 otherwise.
    Shape,
    /// `alertcondition()`: 1 on a bar it fires, 0 otherwise.
    Condition,
}

impl OutputKind {
    /// Whether its values are 1 or 0, filtered with "is true" / "is false".
    pub fn is_boolean(self) -> bool {
        matches!(self, Self::Shape | Self::Condition)
    }
}

#[derive(Clone, Debug)]
pub struct Column {
    /// Unique within the indicator: a repeated title gets a counter.
    pub title: String,
    site: usize,
    pub kind: OutputKind,
    /// Drawn with `display = display.none`: computed for filters, not shown as a column by default.
    pub hidden: bool,
}

#[derive(Debug)]
pub struct Observation {
    pub bar_open: i64,
    pub bars: usize,
    /// Each column's value on the previous and the latest closed bar.
    pub values: Vec<Pair>,
    pub snapshot: Snapshot,
}

pub type Row = (InstrumentId, Result<Observation, String>);

pub struct Indicator {
    program: CompiledProgram,
    inputs: HashMap<String, InputValue>,
    pub columns: Vec<Column>,
    needs_session_calendar: bool,
}

impl Indicator {
    pub fn compile(source: &str, inputs: HashMap<String, InputValue>) -> Result<Self, String> {
        let program = compiler::compile(source, Limits::default(), &LibraryRegistry);
        let mut needs_session_calendar = false;
        check_program(&program, &mut needs_session_calendar)?;
        if program.declaration.script_type != ScriptType::Indicator {
            return Err("Open a Pine indicator to screen its outputs.".into());
        }
        let columns = columns(&program.statements);
        if columns.is_empty() {
            return Err("The indicator needs a top-level plot, plotshape, plotchar, plotarrow or alertcondition to screen.".into());
        }
        let inputs = crate::pine_studio::inputs::prune_values(&inputs, &program.input_schema);
        Ok(Self {
            program,
            inputs,
            columns,
            needs_session_calendar,
        })
    }

    pub fn input_schema(&self) -> &crate::pine::compiler::program::InputSchema {
        &self.program.input_schema
    }

    fn evaluate(
        &self,
        market: &InstrumentId,
        bars: &[Kline],
        settings: Settings,
        cancellation: Arc<AtomicBool>,
    ) -> Result<Observation, String> {
        if market.source.is_indian_market() && self.needs_session_calendar {
            return Err("This indicator uses session flags. An Indian exchange session calendar is unavailable.".into());
        }
        // Provider histories are chronological. Use the same instant even if later workers
        // start after a new bucket opens. A shorter feed can still produce valid values.
        let end = bars.partition_point(|b| b.close_time < settings.cutoff);
        let bars = &bars[end.saturating_sub(settings.depth)..end];
        let last = bars
            .last()
            .ok_or("No closed bars in the requested history.")?;
        if settings.cutoff - last.close_time > stale_after(settings.timeframe) {
            return Err(format!(
                "No new bars since {}: the market may be halted or delisted.",
                crate::format::iso8601(last.close_time)[..10].to_owned()
            ));
        }
        let symbol =
            SymbolInfo::for_market(&market.api_symbol(), market.source, ChartKind::Standard);
        let mut session = Session::new(
            self.program.clone(),
            self.inputs.clone(),
            Limits::default(),
            None,
            symbol,
            None,
            None,
        );
        session.fixed_bar_seconds = Some(settings.timeframe.nominal_ms() as f64 / 1000.);
        session.set_cancellation(cancellation);
        session
            .load_history(bars, false, None)
            .map_err(|err| match err {
                RunError::Script(d) => format!("{} · {}", d.code, d.message),
                RunError::Rejection => "The provider returned out-of-order candles.".into(),
            })?;
        let value = |col: &Column, index: usize| -> Option<f64> {
            if col.kind == OutputKind::Condition {
                let events = &session.working.alerts;
                if events
                    .iter()
                    .rev()
                    .take_while(|e| e.bar >= index)
                    .any(|e| e.bar == index && e.site == col.site)
                {
                    return Some(1.);
                }
                // Earlier events can have fallen out of the runtime's bounded alert history.
                if events.len() == crate::pine::builtins::alert::ALERT_LIMIT
                    && events.first()?.bar >= index
                {
                    return None;
                }
                return Some(0.);
            }
            let state = &session.working;
            match col.kind {
                OutputKind::Shape => {
                    let marked = state.markers.get(&col.site)?.values.get(index).copied();
                    Some(if marked.unwrap_or(false) { 1. } else { 0. })
                }
                OutputKind::Arrow => state.arrows.get(&col.site)?.values.get(index).copied()?,
                _ => state.plots.get(&col.site)?.values.get(index).copied()?,
            }
            .filter(|n| n.is_finite())
        };
        let latest = bars.len() - 1;
        let values = self
            .columns
            .iter()
            .map(|c| {
                [
                    latest.checked_sub(1).and_then(|i| value(c, i)),
                    value(c, latest),
                ]
            })
            .collect();
        Ok(Observation {
            bar_open: last.open_time,
            bars: bars.len(),
            values,
            snapshot: Snapshot::from_bars(bars).unwrap_or_default(),
        })
    }
}

/// The top-level output calls, in source order, each titled by its `title` or second positional
/// argument when that is a string literal.
fn columns(statements: &[Statement]) -> Vec<Column> {
    let mut columns: Vec<Column> = Vec::new();
    for statement in statements {
        let expr = match statement {
            Statement::Expression(expr) | Statement::Declaration { value: expr, .. } => expr,
            _ => continue,
        };
        let Expression::Call {
            name,
            site,
            arguments,
            ..
        } = expr
        else {
            continue;
        };
        // `offset`'s place among the positional arguments.
        let (kind, fallback, offset_at) = match name.as_str() {
            "plot" => (OutputKind::Plot, "Plot", Some(7)),
            "plotarrow" => (OutputKind::Arrow, "Arrow", Some(4)),
            "plotshape" => (OutputKind::Shape, "Shape", Some(5)),
            "plotchar" => (OutputKind::Shape, "Character", Some(5)),
            "alertcondition" => (OutputKind::Condition, "Condition", None),
            _ => continue,
        };
        let named = |key: &str| arguments.iter().find(|a| a.name.as_deref() == Some(key));
        // A shifted output is drawn `offset` bars away from the bar that computed it: its value
        // on the last bar is not what the chart shows there, so it is no column to screen on.
        let offset = named("offset").or_else(|| {
            offset_at.and_then(|i| arguments.iter().filter(|a| a.name.is_none()).nth(i))
        });
        if offset.is_some_and(|a| !matches!(&a.value, Expression::Literal(Literal::Int(0), _))) {
            continue;
        }
        let title = named("title")
            .or_else(|| arguments.iter().filter(|a| a.name.is_none()).nth(1))
            .and_then(|a| match &a.value {
                Expression::Literal(Literal::String(s), _) if !s.trim().is_empty() => {
                    Some(s.trim().to_owned())
                }
                _ => None,
            })
            .unwrap_or_else(|| format!("{fallback} {}", columns.len() + 1));
        let hidden = named("display").is_some_and(
            |a| matches!(&a.value, Expression::Identifier(id, _) if id == "display.none"),
        );
        let mut unique = title.clone();
        let mut copy = 1;
        while columns.iter().any(|c| c.title == unique) {
            copy += 1;
            unique = format!("{title} ({copy})");
        }
        columns.push(Column {
            title: unique,
            site: *site,
            kind,
            hidden,
        });
    }
    columns
}

/// Whether a feature warning leaves every value a screen reads as it is: an ignored argument such
/// as `explicit_plot_zorder` or `linestyle` only changes the drawing, and a shifted (`offset`)
/// output is no column at all. An ignored `timeframe` (the script would run on another timeframe)
/// changes the values, as does every other kind of warning.
fn only_drawing(code: &str, message: &str) -> bool {
    const CHANGE_VALUES: [&str; 2] = ["timeframe", "timeframe_gaps"];
    code == "PINE7001"
        && message
            .split('`')
            .nth(1)
            .is_some_and(|argument| !CHANGE_VALUES.contains(&argument))
}

fn check_program(
    program: &CompiledProgram,
    needs_session_calendar: &mut bool,
) -> Result<(), String> {
    if let Some(d) = program.diagnostics.iter().find(|d| {
        d.severity == DiagnosticSeverity::Error
            || (d.code.starts_with("PINE7") && !only_drawing(&d.code, &d.message))
    }) {
        return Err(format!("{} · {}", d.code, d.message));
    }
    // The chart's external-series provider can fall back to chart data on a failed request.
    // A screen must not turn an unavailable foreign feed into a valid-looking match.
    let mut request = None;
    traversal::for_each_call(&program.statements, &mut |name, _| {
        if name.starts_with("request.") {
            request = Some(name.to_owned());
        }
    });
    if let Some(name) = request {
        return Err(format!(
            "{name}() needs external data. Screens currently use the selected market's candles only."
        ));
    }
    let mut uses_clock = false;
    traversal::for_each_identifier(&program.statements, &mut |name, _| {
        uses_clock |= name == "timenow";
        *needs_session_calendar |= name.starts_with("session.is");
    });
    if uses_clock {
        return Err(
            "timenow reads the live clock. Use time or time_close for a reproducible screen."
                .into(),
        );
    }
    for library in program.imports.iter().filter_map(|i| i.library.as_ref()) {
        check_program(library, needs_session_calendar)?;
    }
    Ok(())
}

/// How long after its last bar closed a market counts as no longer trading: five bars, and never
/// less than four days, so weekends, exchange holidays and overnight sessions pass.
fn stale_after(timeframe: Timeframe) -> i64 {
    (timeframe.nominal_ms() * 5).max(4 * 86_400_000)
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub timeframe: Timeframe,
    pub depth: usize,
    pub cutoff: i64,
}
