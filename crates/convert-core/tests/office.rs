//! Conversions through LibreOffice. They need it installed, and say so and
//! pass when it is not. Continuous integration installs it and sets
//! `REQUIRE_LIBREOFFICE`, so there they cannot be skipped unnoticed.

use std::fs;
use std::io::{Cursor, ErrorKind, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;

use convert_core::{CancelToken, Converter};
use convert_types::{Engine, Event, Format, Job, Options};
use image::DynamicImage;
use rust_xlsxwriter::{Chart, ChartFormat, ChartSolidFill, ChartType, Workbook};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

fn office() -> Option<Converter> {
    let converter = Converter::new();
    if converter.capabilities().libreoffice.is_none() {
        assert!(
            std::env::var_os("REQUIRE_LIBREOFFICE").is_none(),
            "LibreOffice was not found"
        );
        eprintln!("skipped: LibreOffice is not installed");
        return None;
    }
    Some(converter)
}

fn convert(converter: &Converter, path: &Path, target: Format) -> (Vec<String>, Engine) {
    let jobs = [Job {
        id: 0,
        path: path.display().to_string(),
    }];
    let events = Mutex::new(Vec::new());
    converter.convert(
        &jobs,
        &Options::new(target),
        &CancelToken::new(),
        &|event| {
            events.lock().unwrap().push(event);
        },
    );
    match events.into_inner().unwrap().pop() {
        Some(Event::Finished {
            outputs, engine, ..
        }) => (outputs, engine),
        event => panic!("{event:?}"),
    }
}

#[test]
fn opens_formats_only_libreoffice_knows() {
    let Some(converter) = office() else { return };
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Thư mời (bản cũ).rtf");
    fs::write(&path, r"{\rtf1\ansi {\b Hello} from an old file\par}").unwrap();

    let (outputs, engine) = convert(&converter, &path, Format::Md);
    assert_eq!(engine, Engine::LibreOffice);
    let text = fs::read_to_string(&outputs[0]).unwrap();
    assert_eq!(text.trim(), "**Hello** from an old file");

    let (outputs, _) = convert(&converter, &path, Format::Pdf);
    assert!(fs::read(&outputs[0]).unwrap().starts_with(b"%PDF"));
    let (outputs, _) = convert(&converter, &path, Format::Docx);
    assert!(fs::read(&outputs[0]).unwrap().starts_with(b"PK"));
}

/// Hardening LibreOffice must not cost content: one of its security settings
/// silently drops every chart.
#[test]
fn charts_stay_in_the_result() {
    let Some(converter) = office() else { return };
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("chart.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_column(0, 0, [3, 9, 6]).unwrap();
    let mut chart = Chart::new(ChartType::Column);
    chart
        .add_series()
        .set_values(("Sheet1", 0, 0, 2, 0))
        .set_format(ChartFormat::new().set_solid_fill(ChartSolidFill::new().set_color("#C81E8C")));
    sheet.insert_chart(1, 1, &chart).unwrap();
    workbook.save(&path).unwrap();

    let (outputs, engine) = convert(&converter, &path, Format::Pdf);
    assert_eq!(engine, Engine::LibreOffice);
    let (pages, _) = convert(&converter, Path::new(&outputs[0]), Format::Png);
    let page = image::open(&pages[0]).unwrap().to_rgb8();
    let bars = page
        .pixels()
        .filter(|pixel| pixel.0 == [0xc8, 0x1e, 0x8c])
        .count();
    assert!(bars > 1_000, "only {bars} pixels of the chart");
}

/// A document can name a picture on a server. Opening it would tell that
/// server who is reading, so nothing may connect.
#[test]
fn a_linked_picture_is_not_fetched() {
    let Some(converter) = office() else { return };
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    DynamicImage::new_rgb8(40, 40)
        .save(root.join("a.png"))
        .unwrap();
    fs::write(root.join("page.md"), "Before\n\n![x](a.png)\n\nAfter\n").unwrap();
    let (outputs, _) = convert(&Converter::built_in(), &root.join("page.md"), Format::Docx);

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let address = format!("http://{}/a.png", server.local_addr().unwrap());
    let linked = root.join("linked.docx");
    fs::write(
        &linked,
        link_picture(&fs::read(&outputs[0]).unwrap(), &address),
    )
    .unwrap();

    let (outputs, engine) = convert(&converter, &linked, Format::Pdf);
    assert_eq!(engine, Engine::LibreOffice);
    assert!(fs::read(&outputs[0]).unwrap().starts_with(b"%PDF"));
    match server.accept() {
        Err(error) if error.kind() == ErrorKind::WouldBlock => {}
        connection => panic!("something connected: {connection:?}"),
    }
}

/// Replace the embedded picture of a document with a link.
fn link_picture(document: &[u8], address: &str) -> Vec<u8> {
    let mut source = ZipArchive::new(Cursor::new(document)).unwrap();
    let mut result = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..source.len() {
        let mut file = source.by_index(index).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name.ends_with("document.xml") {
            data = replace(&data, "r:embed=", "r:link=");
        } else if name.ends_with("document.xml.rels") {
            let target = format!("Target=\"{address}\" TargetMode=\"External\"");
            data = replace(&data, "Target=\"media/image0.png\"", &target);
        }
        result
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        result.write_all(&data).unwrap();
    }
    result.finish().unwrap().into_inner()
}

fn replace(data: &[u8], from: &str, to: &str) -> Vec<u8> {
    let text = std::str::from_utf8(data).unwrap();
    assert!(text.contains(from), "{from}");
    text.replace(from, to).into_bytes()
}
