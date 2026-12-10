//! Screener filters: one indicator output tested against a number, a range or another output on
//! the latest closed bar. Crossings and channel entries also read the bar before it, with the
//! same boundaries as Pine's `ta.crossover` (`a > b` now, `a <= b` before).

use serde::{Deserialize, Serialize};

/// An output's value on the bar before the latest closed one, and on the latest.
pub type Pair = [Option<f64>; 2];

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum Operator {
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
    Equal,
    NotEqual,
    Crossing,
    CrossingUp,
    CrossingDown,
    WithinRange,
    OutsideRange,
    EnteringChannel,
    ExitingChannel,
    IsTrue,
    IsFalse,
}

impl Operator {
    /// What a plot's filter can ask, in menu order.
    pub const NUMERIC: [Self; 13] = [
        Self::Greater,
        Self::GreaterOrEqual,
        Self::Less,
        Self::LessOrEqual,
        Self::Equal,
        Self::NotEqual,
        Self::Crossing,
        Self::CrossingUp,
        Self::CrossingDown,
        Self::WithinRange,
        Self::OutsideRange,
        Self::EnteringChannel,
        Self::ExitingChannel,
    ];
    /// What an alert condition or a shape's filter can ask.
    pub const CONDITION: [Self; 2] = [Self::IsTrue, Self::IsFalse];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Greater => "Greater than",
            Self::GreaterOrEqual => "Greater or equal",
            Self::Less => "Less than",
            Self::LessOrEqual => "Less or equal",
            Self::Equal => "Equal to",
            Self::NotEqual => "Not equal to",
            Self::Crossing => "Crossing",
            Self::CrossingUp => "Crossing up",
            Self::CrossingDown => "Crossing down",
            Self::WithinRange => "Within range",
            Self::OutsideRange => "Outside range",
            Self::EnteringChannel => "Entering channel",
            Self::ExitingChannel => "Exiting channel",
            Self::IsTrue => "Is true",
            Self::IsFalse => "Is false",
        }
    }

    /// The short form a filter pill shows.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Greater => ">",
            Self::GreaterOrEqual => "≥",
            Self::Less => "<",
            Self::LessOrEqual => "≤",
            Self::Equal => "=",
            Self::NotEqual => "≠",
            Self::Crossing => "crosses",
            Self::CrossingUp => "crosses up",
            Self::CrossingDown => "crosses down",
            Self::WithinRange => "within",
            Self::OutsideRange => "outside",
            Self::EnteringChannel => "enters",
            Self::ExitingChannel => "exits",
            Self::IsTrue => "is true",
            Self::IsFalse => "is false",
        }
    }

    /// How many operands follow the output: none, a target, or the two edges of a range.
    pub const fn operands(self) -> usize {
        match self {
            Self::IsTrue | Self::IsFalse => 0,
            Self::WithinRange
            | Self::OutsideRange
            | Self::EnteringChannel
            | Self::ExitingChannel => 2,
            _ => 1,
        }
    }

    /// Whether the previous bar is read as well as the latest.
    pub const fn reads_previous_bar(self) -> bool {
        matches!(
            self,
            Self::Crossing
                | Self::CrossingUp
                | Self::CrossingDown
                | Self::EnteringChannel
                | Self::ExitingChannel
        )
    }
}

/// What an output is compared with: a number, or another output of the same indicator by title.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum Operand {
    Value(f64),
    Output(String),
}

impl Default for Operand {
    fn default() -> Self {
        Self::Value(0.0)
    }
}

impl Operand {
    fn pair(&self, lookup: &dyn Fn(&str) -> Option<Pair>) -> Option<Pair> {
        match self {
            Self::Value(value) => Some([Some(*value); 2]),
            Self::Output(title) => lookup(title),
        }
    }

    /// The operand as a pill writes it.
    pub fn text(&self) -> String {
        match self {
            Self::Value(value) => format_number(*value),
            Self::Output(title) => title.clone(),
        }
    }
}

/// A number without trailing zeros: `60`, `1.5`, `-0.25`.
pub fn format_number(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Filter {
    /// The output's title, as the screener names its column.
    pub output: String,
    pub operator: Operator,
    pub first: Operand,
    pub second: Operand,
}

impl Filter {
    pub fn new(output: impl Into<String>, operator: Operator, first: Operand) -> Self {
        Self {
            output: output.into(),
            operator,
            first,
            second: Operand::default(),
        }
    }

    pub fn range(output: impl Into<String>, operator: Operator, low: f64, high: f64) -> Self {
        Self {
            output: output.into(),
            operator,
            first: Operand::Value(low),
            second: Operand::Value(high),
        }
    }

    /// Whether the row passes. `None` when a value the test needs is missing: an unknown is
    /// never a match.
    pub fn matches(&self, lookup: &dyn Fn(&str) -> Option<Pair>) -> Option<bool> {
        let [previous, latest] = lookup(&self.output)?;
        let latest = latest?;
        let operator = self.operator;
        if operator.operands() == 0 {
            return Some((latest != 0.0) == (operator == Operator::IsTrue));
        }
        let [prior_a, a] = self.first.pair(lookup)?;
        let a = a?;
        if operator.operands() == 1 {
            return Some(match operator {
                Operator::Greater => latest > a,
                Operator::GreaterOrEqual => latest >= a,
                Operator::Less => latest < a,
                Operator::LessOrEqual => latest <= a,
                Operator::Equal => close_to(latest, a),
                Operator::NotEqual => !close_to(latest, a),
                _ => {
                    let (previous, prior_a) = (previous?, prior_a?);
                    let up = latest > a && previous <= prior_a;
                    let down = latest < a && previous >= prior_a;
                    match operator {
                        Operator::CrossingUp => up,
                        Operator::CrossingDown => down,
                        _ => up || down,
                    }
                }
            });
        }
        let [prior_b, b] = self.second.pair(lookup)?;
        let inside_now = within(latest, a, b?);
        Some(match operator {
            Operator::WithinRange => inside_now,
            Operator::OutsideRange => !inside_now,
            _ => {
                let inside_before = within(previous?, prior_a?, prior_b?);
                if operator == Operator::EnteringChannel {
                    !inside_before && inside_now
                } else {
                    inside_before && !inside_now
                }
            }
        })
    }

    /// How a pill reads: `RSI within 60 – 80`, `Upside breakout is true`.
    pub fn summary(&self) -> String {
        match self.operator.operands() {
            0 => format!("{} {}", self.output, self.operator.symbol()),
            1 => format!(
                "{} {} {}",
                self.output,
                self.operator.symbol(),
                self.first.text()
            ),
            _ => format!(
                "{} {} {} – {}",
                self.output,
                self.operator.symbol(),
                self.first.text(),
                self.second.text()
            ),
        }
    }
}

fn within(value: f64, a: f64, b: f64) -> bool {
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    (low..=high).contains(&value)
}

/// Plot values come out of float arithmetic: a level the script set exactly is equal within a
/// relative hair.
fn close_to(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Whether every filter passes: `Some(false)` as soon as one fails, `None` if none fails but one
/// could not be decided.
pub fn evaluate(filters: &[Filter], lookup: &dyn Fn(&str) -> Option<Pair>) -> Option<bool> {
    let mut outcome = Some(true);
    for filter in filters {
        match filter.matches(lookup) {
            Some(false) => return Some(false),
            None => outcome = None,
            Some(true) => {}
        }
    }
    outcome
}
