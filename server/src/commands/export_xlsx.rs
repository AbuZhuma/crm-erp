//! A page as an Excel file (docs/027): the first sheet sums up what was exported — the
//! page, its range, when and by whom — and lists the blocks; every block with numbers has
//! its own sheet. Numbers stay numbers, days are dates, time is hours and minutes, so the
//! file can be counted further.

use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxError};

use super::export_labels as labels;
use super::export_table::{Cell, Table};
use crate::i18n::Strings;

/// Excel allows 31 characters in a sheet name, and none of these.
const MAX_SHEET_NAME: usize = 31;
const NOT_IN_NAME: &[char] = &['[', ']', ':', '*', '?', '/', '\\'];
/// Characters a column is wide at most.
const MAX_WIDTH: usize = 52;

/// A block of the page: its title and its table, none for one with no numbers.
pub struct Block {
    pub title: String,
    pub table: Option<Table>,
}

struct Formats {
    bold: Format,
    title: Format,
    day: Format,
    hours: Format,
    whole: Format,
    decimals: Vec<Format>,
}

impl Formats {
    fn new(s: &Strings) -> Self {
        let day = if s.day_first {
            "dd.mm.yyyy"
        } else {
            "yyyy-mm-dd"
        };
        Formats {
            bold: Format::new().set_bold(),
            title: Format::new().set_bold().set_font_size(13),
            day: Format::new().set_num_format(day),
            hours: Format::new().set_num_format("[h]:mm"),
            whole: Format::new().set_num_format("#,##0"),
            decimals: (1..=6)
                .map(|n| Format::new().set_num_format(format!("#,##0.{}", "0".repeat(n))))
                .collect(),
        }
    }

    /// As many decimals as the API wrote.
    fn number(&self, text: &str) -> &Format {
        let places = text.split_once('.').map_or(0, |(_, d)| d.len());
        match places {
            0 => &self.whole,
            n => &self.decimals[n.min(self.decimals.len()) - 1],
        }
    }
}

/// A unique sheet name Excel accepts.
fn sheet_name(title: &str, taken: &mut Vec<String>, n: usize, s: &Strings) -> String {
    let clean: String = title
        .chars()
        .map(|c| if NOT_IN_NAME.contains(&c) { ' ' } else { c })
        .collect();
    let clean = clean.trim().trim_matches('\'').trim();
    let base = if clean.is_empty() {
        format!("{} {n}", s.export_sheet)
    } else {
        clean.to_string()
    };
    let mut k = 1;
    loop {
        let suffix = if k == 1 {
            String::new()
        } else {
            format!(" ({k})")
        };
        let room = MAX_SHEET_NAME - suffix.chars().count();
        let name: String = base
            .chars()
            .take(room)
            .collect::<String>()
            .trim_end()
            .to_string()
            + &suffix;
        // Excel compares sheet names without case.
        if !taken
            .iter()
            .any(|t| t.to_lowercase() == name.to_lowercase())
        {
            taken.push(name.clone());
            return name;
        }
        k += 1;
    }
}

/// Days since 30.12.1899: how Excel keeps a date.
fn excel_day(d: chrono::NaiveDate) -> f64 {
    let epoch = chrono::NaiveDate::from_ymd_opt(1899, 12, 30).unwrap_or_default();
    (d - epoch).num_days() as f64
}

fn write_cell(
    ws: &mut Worksheet,
    row: u32,
    col: u16,
    c: &Cell,
    f: &Formats,
) -> Result<(), XlsxError> {
    match c {
        Cell::Empty => {}
        Cell::Text(t) => {
            ws.write_string(row, col, t)?;
        }
        Cell::Day(d) => {
            ws.write_number_with_format(row, col, excel_day(*d), &f.day)?;
        }
        Cell::Number(n) => match n.parse::<f64>() {
            Ok(v) => {
                ws.write_number_with_format(row, col, v, f.number(n))?;
            }
            Err(_) => {
                ws.write_string(row, col, n)?;
            }
        },
        Cell::Duration(secs) => {
            ws.write_number_with_format(row, col, *secs as f64 / 86_400.0, &f.hours)?;
        }
    }
    Ok(())
}

fn write_table(ws: &mut Worksheet, t: &Table, f: &Formats, s: &Strings) -> Result<(), XlsxError> {
    ws.write_string_with_format(0, 0, &t.title, &f.title)?;
    if let Some((from, to)) = &t.range {
        ws.write_string(
            1,
            0,
            format!("{}: {}", s.export_range, labels::range_text(from, to, s)),
        )?;
    }
    let top = 3;
    for (i, h) in t.head.iter().enumerate() {
        ws.write_string_with_format(top, col(i), h, &f.bold)?;
        ws.set_column_width(col(i), width(t, i))?;
    }
    for (r, row) in t.rows.iter().enumerate() {
        let at = top + 1 + r as u32;
        for (i, c) in row.iter().enumerate() {
            write_cell(ws, at, col(i), c, f)?;
        }
    }
    let below = top + 2 + t.rows.len() as u32;
    for (at, note) in (below..).zip(&t.notes) {
        ws.write_string(at, 0, note)?;
    }
    ws.set_freeze_panes(top + 1, 0)?;
    Ok(())
}

/// Wide enough for the column's title and its longest text, within reason.
fn width(t: &Table, i: usize) -> f64 {
    let least = if i == 0 { 26 } else { 12 };
    let text = t
        .rows
        .iter()
        .filter_map(|r| match r.get(i) {
            Some(Cell::Text(s)) => Some(s.chars().count()),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let head = t.head.get(i).map_or(0, |h| h.chars().count());
    (head.max(text) + 2).clamp(least, MAX_WIDTH) as f64
}

fn col(i: usize) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}

/// One table on one sheet (docs/032): a table of a section, not a page of blocks.
pub fn table_book(t: &Table, s: &Strings) -> Result<Vec<u8>, XlsxError> {
    let f = Formats::new(s);
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name(sheet_name(&t.title, &mut Vec::new(), 1, s))?;
    write_table(ws, t, &f, s)?;
    wb.save_to_buffer()
}

/// The file: the summary `about` (label and value), then a sheet per block with numbers.
pub fn workbook(
    about: &[(String, String)],
    blocks: &[Block],
    s: &Strings,
) -> Result<Vec<u8>, XlsxError> {
    let f = Formats::new(s);
    let mut wb = Workbook::new();
    let mut taken = vec![s.export_summary.to_string()];
    let mut names = Vec::new();
    for (n, b) in blocks.iter().enumerate() {
        names.push(
            b.table
                .as_ref()
                .map(|_| sheet_name(&b.title, &mut taken, n + 1, s)),
        );
    }
    let summary = wb.add_worksheet();
    summary.set_name(s.export_summary)?;
    for (r, (label, value)) in about.iter().enumerate() {
        summary.write_string_with_format(r as u32, 0, label, &f.bold)?;
        summary.write_string(r as u32, 1, value)?;
    }
    let top = about.len() as u32 + 1;
    for (i, h) in [s.export_sheet, s.export_block, s.export_range]
        .iter()
        .enumerate()
    {
        summary.write_string_with_format(top, col(i), *h, &f.bold)?;
    }
    for (r, (b, name)) in blocks.iter().zip(&names).enumerate() {
        let at = top + 1 + r as u32;
        summary.write_string(at, 0, name.as_deref().unwrap_or("—"))?;
        summary.write_string(at, 1, &b.title)?;
        let range = match &b.table {
            Some(t) => t
                .range
                .as_ref()
                .map(|(from, to)| labels::range_text(from, to, s))
                .unwrap_or_default(),
            None => s.export_skipped.to_string(),
        };
        summary.write_string(at, 2, range)?;
    }
    summary.set_column_width(0, 34)?;
    summary.set_column_width(1, 44)?;
    summary.set_column_width(2, 28)?;
    for (b, name) in blocks.iter().zip(&names) {
        if let (Some(t), Some(name)) = (&b.table, name) {
            let ws = wb.add_worksheet();
            ws.set_name(name)?;
            write_table(ws, t, &f, s)?;
        }
    }
    wb.save_to_buffer()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn sheet_names_are_unique_short_and_clean() {
        let s = Lang::Ru.strings();
        let mut taken = vec!["Сводка".to_string()];
        assert_eq!(
            sheet_name("Время: по дням / неделям", &mut taken, 1, s),
            "Время  по дням   неделям"
        );
        assert_eq!(sheet_name("сводка", &mut taken, 2, s), "сводка (2)");
        let long = "Очень длинное название блока на странице";
        let a = sheet_name(long, &mut taken, 3, s);
        let b = sheet_name(long, &mut taken, 4, s);
        assert_eq!(a.chars().count(), 31);
        assert!(b.ends_with(" (2)") && b.chars().count() <= 31, "{b}");
        assert_eq!(sheet_name(" ? ", &mut taken, 5, s), "Лист 5");
    }

    #[test]
    fn excel_counts_days_from_1899() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        assert_eq!(excel_day(d), 46380.0);
    }
}
