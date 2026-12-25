//! A block's numbers as a table (docs/027), the one shape every export is written from:
//! a CSV of one block or of a result of the analytics screen, a sheet of a page's Excel
//! file. Numbers stay exact, as the API writes them; only names are added.

use chrono::NaiveDate;

pub enum Cell {
    Empty,
    Text(String),
    Day(NaiveDate),
    /// A decimal as the API writes it: "1250.50".
    Number(String),
    /// Seconds.
    Duration(i64),
}

pub struct Table {
    pub title: String,
    /// The days counted, as `YYYY-MM-DD`.
    pub range: Option<(String, String)>,
    pub head: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// Series not shown, and why.
    pub notes: Vec<String>,
}

/// The file people open in a spreadsheet: a byte order mark, so it reads as UTF-8; dates
/// as `YYYY-MM-DD`, time as hours and minutes, numbers with a point.
pub fn csv(t: &Table) -> String {
    let mut buf = String::from('\u{feff}');
    super::export::line(&mut buf, ',', t.head.iter().map(|h| (h.as_str(), true)));
    for row in &t.rows {
        let cells: Vec<(String, bool)> = row
            .iter()
            .map(|c| match c {
                Cell::Empty => (String::new(), false),
                Cell::Text(t) => (t.clone(), true),
                Cell::Day(d) => (d.to_string(), false),
                Cell::Number(n) => (n.clone(), false),
                Cell::Duration(secs) => (hours(*secs), false),
            })
            .collect();
        super::export::line(&mut buf, ',', cells.iter().map(|(s, t)| (s.as_str(), *t)));
    }
    buf
}

/// "112:30", or "0:00:45" when there are seconds.
pub fn hours(secs: i64) -> String {
    let sign = if secs < 0 { "-" } else { "" };
    let a = secs.unsigned_abs();
    let (h, m, s) = (a / 3600, a / 60 % 60, a % 60);
    if s == 0 {
        format!("{sign}{h}:{m:02}")
    } else {
        format!("{sign}{h}:{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_and_minutes() {
        assert_eq!(hours(0), "0:00");
        assert_eq!(hours(405_000), "112:30");
        assert_eq!(hours(45), "0:00:45");
        assert_eq!(hours(-3600), "-1:00");
    }

    #[test]
    fn csv_keeps_numbers_and_guards_text() {
        let t = Table {
            title: "x".into(),
            range: None,
            head: vec!["С".into(), "Сумма, KGS".into()],
            rows: vec![
                vec![
                    Cell::Day(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
                    Cell::Number("100.75".into()),
                ],
                vec![Cell::Text("=1+1".into()), Cell::Duration(5400)],
            ],
            notes: vec![],
        };
        assert_eq!(
            csv(&t),
            "\u{feff}С,\"Сумма, KGS\"\r\n2026-12-01,100.75\r\n'=1+1,1:30\r\n"
        );
    }
}
