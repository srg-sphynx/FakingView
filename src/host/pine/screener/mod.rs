//! Historical Pine screens. The compiled script, inputs and cutoff belong to the scan.
//! Each market gets a fresh session and its own provider's candle history.

mod batch;
#[cfg(test)]
mod tests;

pub const BREAKOUT: &str = include_str!("range-breakout.pine");
pub const NSE_EXAMPLE: &str = "INDMONEY:NSE:RELIANCE, INDMONEY:NSE:TCS, INDMONEY:NSE:HDFCBANK, INDMONEY:NSE:ICICIBANK, INDMONEY:NSE:INFY, INDMONEY:NSE:SBIN, INDMONEY:NSE:BHARTIARTL, INDMONEY:NSE:LT, INDMONEY:NSE:ITC, INDMONEY:NSE:AXISBANK";

pub use batch::{Scan, markets};

use crate::model::{ChartKind, InstrumentId, Kline, Timeframe};
use crate::pine::compiler::{
    self,
    program::{CompiledProgram, InputValue, ScriptType, SymbolInfo},
};
use crate::pine::runtime::session::{RunError, Session};
use crate::pine::syntax::{
    ast::{Expression, Statement},
    traversal,
};
use crate::pine::{DiagnosticSeverity, Limits};
use crate::pine_studio::library::registry::LibraryRegistry;
use std::collections::HashMap;
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Clone)]
pub struct Column {
    pub title: String,
    site: usize,
    pub condition: bool,
}

#[derive(Debug)]
pub struct Observation {
    pub bar_open: i64,
    pub bars: usize,
    pub values: Vec<[Option<f64>; 2]>, // previous and latest closed bars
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
        let mut columns = Vec::new();
        for statement in &program.statements {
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
            let condition = name == "alertcondition";
            if !condition && name != "plot" {
                continue;
            }
            let title = arguments
                .iter()
                .find(|a| a.name.as_deref() == Some("title"))
                .or_else(|| arguments.iter().filter(|a| a.name.is_none()).nth(1))
                .and_then(|a| match &a.value {
                    Expression::Literal(crate::pine::syntax::ast::Literal::String(s), _)
                        if !s.is_empty() =>
                    {
                        Some(s.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| {
                    format!(
                        "{} {}",
                        if condition { "Condition" } else { "Plot" },
                        columns.len() + 1
                    )
                });
            columns.push(Column {
                title,
                site: *site,
                condition,
            });
        }
        if columns.is_empty() {
            return Err(
                "The indicator needs a top-level plot() or alertcondition() to screen.".into(),
            );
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
            if col.condition {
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
            session
                .working
                .plots
                .get(&col.site)?
                .values
                .get(index)
                .copied()
                .flatten()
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
        })
    }
}

fn check_program(
    program: &CompiledProgram,
    needs_session_calendar: &mut bool,
) -> Result<(), String> {
    if let Some(d) = program
        .diagnostics
        .iter()
        .find(|d| d.severity == DiagnosticSeverity::Error || d.code.starts_with("PINE7"))
    {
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

#[derive(Clone, Copy)]
pub struct Settings {
    pub timeframe: Timeframe,
    pub depth: usize,
    pub cutoff: i64,
}
