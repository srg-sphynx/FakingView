//! Screen results as CSV: a header row, then one row per market, fields quoted only when they
//! must be (RFC 4180).

pub fn csv(header: &[String], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for row in std::iter::once(header).chain(rows.iter().map(Vec::as_slice)) {
        let line: Vec<_> = row.iter().map(|field| quote(field)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

fn quote(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// `pine-screen-range-breakout-1D-2026-12-10.csv`: the screen, its timeframe and the day.
pub fn file_name(screen: &str, timeframe: &str, date: &str) -> String {
    let slug: String = screen
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    format!("pine-screen-{slug}-{timeframe}-{date}.csv")
}
