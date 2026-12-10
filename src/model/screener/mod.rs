//! The Pine Screener's domain: filters over an indicator's outputs, the ready-made screens and
//! symbol lists, the market columns read from each symbol's bars, and CSV export. No I/O.

pub mod config;
pub mod export;
pub mod filter;
pub mod preset;
pub mod snapshot;
#[cfg(test)]
mod tests;
pub mod universe;
