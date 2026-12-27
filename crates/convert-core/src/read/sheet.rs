//! Spreadsheets and CSV files.

use std::io::Cursor;

use calamine::{Data, Reader, SheetVisible, open_workbook_auto_from_rs};
use convert_types::ErrorCode;

use super::package::{Package, is_encrypted_office};
use crate::error::{Error, Result};
use crate::model::{Sheet, Value, Workbook};

/// Read an XLSX, XLSM, XLSB, XLS or ODS workbook. Formulas give the value the
/// spreadsheet application saved with them.
pub fn read(bytes: &[u8]) -> Result<Workbook> {
    let mut source = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|error| {
        let text = error.to_string().to_ascii_lowercase();
        let locked = text.contains("password")
            || text.contains("encrypt")
            // An XLSX with a password is a compound file without a workbook.
            || (is_encrypted_office(bytes) && Package::open(bytes).is_err() && is_locked(bytes));
        let code = if locked {
            ErrorCode::Encrypted
        } else {
            ErrorCode::Damaged
        };
        Error::new(code, error)
    })?;

    let sheets: Vec<(String, bool)> = source
        .sheets_metadata()
        .iter()
        .map(|sheet| (sheet.name.clone(), sheet.visible != SheetVisible::Visible))
        .collect();
    let mut workbook = Workbook::default();
    for (name, hidden) in sheets {
        // Chart sheets have no cells.
        let Ok(range) = source.worksheet_range(&name) else {
            continue;
        };
        let mut rows: Vec<Vec<Value>> = range
            .rows()
            .map(|row| row.iter().map(value).collect())
            .collect();
        trim(&mut rows);
        workbook.sheets.push(Sheet { name, hidden, rows });
    }
    Ok(workbook)
}

/// The stream name Office gives the content of a file with a password.
fn is_locked(bytes: &[u8]) -> bool {
    let name: Vec<u8> = "EncryptedPackage"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.windows(name.len()).any(|window| window == name)
}

fn value(data: &Data) -> Value {
    match data {
        Data::Empty => Value::Empty,
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => {
            if text.is_empty() {
                Value::Empty
            } else {
                Value::Text(text.clone())
            }
        }
        Data::Int(number) => Value::Number(*number as f64),
        Data::Float(number) => Value::Number(*number),
        Data::Bool(value) => Value::Bool(*value),
        Data::Error(error) => Value::Text(error.to_string()),
        Data::DateTime(date) => {
            let serial = date.as_f64();
            let (year, month, day, hour, minute, second, _) = date.to_ymd_hms_milli();
            let time = if second == 0 {
                format!("{hour:02}:{minute:02}")
            } else {
                format!("{hour:02}:{minute:02}:{second:02}")
            };
            let text = if date.is_duration() || serial < 1.0 {
                time
            } else if serial.fract() == 0.0 {
                format!("{year:04}-{month:02}-{day:02}")
            } else {
                format!("{year:04}-{month:02}-{day:02} {time}")
            };
            Value::Date { serial, text }
        }
    }
}

/// Drop empty rows and columns at the end; formatting alone can extend a
/// sheet to thousands of blank cells.
fn trim(rows: &mut Vec<Vec<Value>>) {
    while rows
        .last()
        .is_some_and(|row| row.iter().all(|value| *value == Value::Empty))
    {
        rows.pop();
    }
    let width = rows
        .iter()
        .filter_map(|row| row.iter().rposition(|value| *value != Value::Empty))
        .max()
        .map_or(0, |last| last + 1);
    for row in rows {
        row.resize(width, Value::Empty);
    }
}

/// Read CSV, TSV and their relatives; the separator is found by counting.
pub fn parse_csv(text: &str, name: &str) -> Result<Workbook> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(separator(text))
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(Error::damaged)?;
        rows.push(record.iter().map(parse_value).collect());
    }
    trim(&mut rows);
    Ok(Workbook {
        sheets: vec![Sheet {
            name: name.to_owned(),
            hidden: false,
            rows,
        }],
    })
}

/// The candidate that splits the first lines most often, and evenly.
fn separator(text: &str) -> u8 {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(20)
        .collect();
    b",;\t|"
        .iter()
        .copied()
        .max_by_key(|candidate| {
            let counts = lines.iter().map(|line| {
                let mut quoted = false;
                line.bytes()
                    .filter(|byte| {
                        quoted ^= *byte == b'"';
                        !quoted && byte == candidate
                    })
                    .count()
            });
            // The line with the fewest separators decides, so a comma inside
            // one sentence does not win over a semicolon on every line.
            let least = counts.clone().min().unwrap_or(0);
            (least, counts.sum::<usize>())
        })
        .unwrap_or(b',')
}

/// Numbers become numbers; codes such as `00123` and long ids stay text.
fn parse_value(text: &str) -> Value {
    if text.is_empty() {
        return Value::Empty;
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let is_number = plain(whole)
        && plain(fraction)
        && digits.len() <= 15
        && (whole == "0" || !whole.starts_with('0'));
    match text.parse::<f64>() {
        Ok(number) if is_number => Value::Number(number),
        _ => Value::Text(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_separator() {
        assert_eq!(separator("a;b;c\n1,5;2;3\n"), b';');
        assert_eq!(separator("a\tb\n1\t2\n"), b'\t');
        assert_eq!(separator("name,note\nAn,\"x;y;z;w\"\n"), b',');
        assert_eq!(separator("one column\nonly\n"), b'|');
    }

    #[test]
    fn keeps_codes_as_text() {
        assert_eq!(parse_value("12.5"), Value::Number(12.5));
        assert_eq!(parse_value("-3"), Value::Number(-3.0));
        assert_eq!(parse_value("0"), Value::Number(0.0));
        for text in [
            "00123",
            "0901234567",
            "1234567890123456",
            "1e5",
            "=1+1",
            "1.",
        ] {
            assert_eq!(parse_value(text), Value::Text(text.into()), "{text}");
        }
    }

    #[test]
    fn trims_blank_edges() {
        let workbook = parse_csv("a,b,,\n1,2,,\n,,,\n", "data").unwrap();
        assert_eq!(workbook.sheets[0].rows.len(), 2);
        assert_eq!(workbook.sheets[0].rows[0].len(), 2);
    }
}
