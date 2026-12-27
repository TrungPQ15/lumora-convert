//! XLSX workbooks and CSV files.

use std::collections::HashSet;

use convert_types::ErrorCode;
use rust_xlsxwriter::{Format as CellFormat, Workbook as XlsxWorkbook, XlsxError};

use crate::error::{Error, Result};
use crate::model::{Sheet, Value, Workbook};

/// Text is always written as text: a cell that starts with `=` in a CSV file
/// must not turn into a formula that runs when the workbook is opened.
pub fn xlsx(workbook: &Workbook) -> Result<Vec<u8>> {
    let mut output = XlsxWorkbook::new();
    let date = CellFormat::new().set_num_format("yyyy-mm-dd");
    let date_time = CellFormat::new().set_num_format("yyyy-mm-dd hh:mm:ss");
    let time = CellFormat::new().set_num_format("hh:mm:ss");
    let mut names = HashSet::new();
    let mut visible = false;
    for sheet in &workbook.sheets {
        let page = output.add_worksheet();
        page.set_name(sheet_name(&sheet.name, &mut names))
            .map_err(failed)?;
        if sheet.hidden {
            page.set_hidden(true);
        } else if !visible {
            visible = true;
            page.set_active(true);
        }
        for (row, values) in sheet.rows.iter().enumerate() {
            let row = u32::try_from(row).map_err(|_| Error::from(ErrorCode::TooLarge))?;
            for (column, value) in values.iter().enumerate() {
                let column = u16::try_from(column).map_err(|_| Error::from(ErrorCode::TooLarge))?;
                match value {
                    Value::Empty => continue,
                    Value::Text(text) => page.write_string(row, column, text),
                    Value::Number(number) => page.write_number(row, column, *number),
                    Value::Bool(value) => page.write_boolean(row, column, *value),
                    Value::Date { serial, .. } => {
                        let format = if *serial < 1.0 {
                            &time
                        } else if serial.fract() == 0.0 {
                            &date
                        } else {
                            &date_time
                        };
                        page.write_number_with_format(row, column, *serial, format)
                    }
                }
                .map_err(failed)?;
            }
        }
        page.autofit();
    }
    output.save_to_buffer().map_err(failed)
}

fn failed(error: XlsxError) -> Error {
    let code = match error {
        XlsxError::RowColumnLimitError | XlsxError::MaxStringLengthExceeded => ErrorCode::TooLarge,
        _ => ErrorCode::WriteFailed,
    };
    Error::new(code, error)
}

/// A name Excel accepts: at most 31 characters, none of `[]:*?/\`, unique.
fn sheet_name(name: &str, taken: &mut HashSet<String>) -> String {
    let clean: String = name
        .chars()
        .map(|c| if "[]:*?/\\".contains(c) { '-' } else { c })
        .collect();
    let clean = clean.trim_matches(['\'', ' ']);
    let clean = if clean.is_empty() { "Sheet" } else { clean };
    let mut number = 1;
    loop {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!(" {number}")
        };
        // Excel counts UTF-16 units.
        let mut room = 31 - suffix.len();
        let base: String = clean
            .chars()
            .take_while(|c| {
                let fits = c.len_utf16() <= room;
                room = room.saturating_sub(c.len_utf16());
                fits
            })
            .collect();
        let candidate = format!("{}{suffix}", base.trim_end());
        if taken.insert(candidate.to_lowercase()) {
            return candidate;
        }
        number += 1;
    }
}

/// CSV with commas. The byte order mark makes Excel read it as UTF-8.
pub fn csv(sheet: &Sheet) -> Result<Vec<u8>> {
    let mut data = "\u{feff}".as_bytes().to_vec();
    let mut writer = csv::WriterBuilder::new()
        .flexible(true)
        .from_writer(&mut data);
    for row in &sheet.rows {
        writer
            .write_record(row.iter().map(Value::display))
            .map_err(Error::write)?;
    }
    writer.flush().map_err(Error::write)?;
    drop(writer);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_names_are_valid_and_unique() {
        let mut taken = HashSet::new();
        assert_eq!(sheet_name("Q1/Q2", &mut taken), "Q1-Q2");
        assert_eq!(sheet_name("q1-q2", &mut taken), "q1-q2 2");
        assert_eq!(sheet_name("  ", &mut taken), "Sheet");
        assert_eq!(sheet_name(&"đ".repeat(40), &mut taken).chars().count(), 31);
    }

    #[test]
    fn csv_quotes_and_marks_utf8() {
        let sheet = Sheet {
            name: "s".into(),
            hidden: false,
            rows: vec![vec![
                Value::Text("a,b".into()),
                Value::Number(1.5),
                Value::Bool(true),
                Value::Empty,
            ]],
        };
        assert_eq!(
            String::from_utf8(csv(&sheet).unwrap()).unwrap(),
            "\u{feff}\"a,b\",1.5,TRUE,\n"
        );
    }
}
