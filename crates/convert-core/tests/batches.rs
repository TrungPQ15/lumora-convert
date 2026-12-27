//! Whole batches through the public interface, with the built-in engine only,
//! so the results do not depend on what is installed.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use convert_core::{CancelToken, Converter};
use convert_types::{Engine, ErrorCode, Event, Format, Job, Options, Summary};
use image::{DynamicImage, Rgb, RgbImage};
use tempfile::TempDir;

const MARKDOWN: &str = "# Báo cáo quý\n\nDoanh thu **tăng** so với *năm trước*, xem \
[trang](https://example.com).\n\n- Hà Nội\n  - Cầu Giấy\n- Đà Nẵng\n\n\
| Tháng | Số lượng |\n|---|---|\n| Một | 120 |\n| Hai | 95 |\n\n![biểu đồ](chart.png)\n";

struct Batch {
    folder: TempDir,
}

struct Outcome {
    events: Vec<Event>,
    summary: Summary,
}

impl Batch {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        fs::write(path.join("report.md"), MARKDOWN).unwrap();
        fs::write(
            path.join("sales.csv"),
            "Mã;Tên;Giá\n001;Bút;5000\n002;=1+1;12.5\n",
        )
        .unwrap();
        fs::write(path.join("notes.txt"), "Ghi chú\n\nDòng hai <b>&\n").unwrap();
        fs::write(
            path.join("page.html"),
            "<title>Trang</title><h1>Xin chào</h1><p>Một <b>hai</b> ba</p>",
        )
        .unwrap();
        let chart = RgbImage::from_fn(320, 160, |x, y| Rgb([(x / 2) as u8, y as u8, 90]));
        DynamicImage::from(chart)
            .save(path.join("chart.png"))
            .unwrap();
        Self { folder }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn run(&self, names: &[&str], options: &Options) -> Outcome {
        self.run_with(names, options, &CancelToken::new())
    }

    fn run_with(&self, names: &[&str], options: &Options, cancel: &CancelToken) -> Outcome {
        let jobs: Vec<Job> = (0..)
            .zip(names)
            .map(|(id, name)| Job {
                id,
                path: self.path(name).display().to_string(),
            })
            .collect();
        let events = Mutex::new(Vec::new());
        let summary = Converter::built_in().convert(&jobs, options, cancel, &|event| {
            events.lock().unwrap().push(event);
        });
        Outcome {
            events: events.into_inner().unwrap(),
            summary,
        }
    }

    /// Convert one file and return the names of its results.
    fn one(&self, name: &str, target: Format) -> Vec<String> {
        let outcome = self.run(&[name], &Options::new(target));
        match outcome.events.as_slice() {
            [
                Event::Started { .. },
                Event::Finished {
                    outputs, engine, ..
                },
            ] => {
                assert_eq!(*engine, Engine::BuiltIn);
                outputs
                    .iter()
                    .map(|path| {
                        let path = Path::new(path);
                        assert!(path.is_file());
                        path.file_name().unwrap().to_string_lossy().into_owned()
                    })
                    .collect()
            }
            events => panic!("{name} to {target:?}: {events:?}"),
        }
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }
}

impl Outcome {
    fn code(&self, job: u32) -> Option<ErrorCode> {
        self.events.iter().find_map(|event| match event {
            Event::Failed { id, code, .. } if *id == job => Some(*code),
            _ => None,
        })
    }
}

#[test]
fn many_kinds_become_pdf_in_one_go() {
    let batch = Batch::new();
    let names = [
        "report.md",
        "sales.csv",
        "notes.txt",
        "page.html",
        "chart.png",
    ];
    let outcome = batch.run(&names, &Options::new(Format::Pdf));
    assert_eq!(
        outcome.summary,
        Summary {
            converted: 5,
            failed: 0,
            cancelled: false
        },
        "{:?}",
        outcome.events
    );
    for name in ["report", "sales", "notes", "page", "chart"] {
        let data = fs::read(batch.path(&format!("{name}.pdf"))).unwrap();
        assert!(data.starts_with(b"%PDF"), "{name}");
    }
}

#[test]
fn text_survives_a_trip_through_pdf() {
    let batch = Batch::new();
    batch.one("report.md", Format::Pdf);
    batch.one("report.pdf", Format::Txt);
    let text = batch.text("report.txt");
    for part in [
        "Báo cáo quý",
        "Doanh thu",
        "tăng",
        "Cầu Giấy",
        "Đà Nẵng",
        "Số lượng",
        "120",
    ] {
        assert!(text.contains(part), "{part} is missing in:\n{text}");
    }
}

#[test]
fn text_survives_a_trip_through_word() {
    let batch = Batch::new();
    batch.one("report.md", Format::Docx);
    assert_eq!(batch.one("report.docx", Format::Md), ["report (1).md"]);
    let expected = MARKDOWN
        .replace("|---|---|", "| --- | --- |")
        .replace("chart.png", "report-images/image-1.png");
    assert_eq!(batch.text("report (1).md"), expected);
    assert!(batch.path("report-images/image-1.png").is_file());
}

#[test]
fn a_pdf_becomes_an_editable_document() {
    let batch = Batch::new();
    batch.one("report.md", Format::Pdf);
    batch.one("report.pdf", Format::Docx);
    batch.one("report.docx", Format::Html);
    let html = batch.text("report.html");
    assert!(html.contains("<h1>Báo cáo quý</h1>"), "{html}");
    assert!(html.contains("<table>"), "{html}");
}

#[test]
fn a_scan_is_reported_instead_of_giving_an_empty_file() {
    let batch = Batch::new();
    batch.one("chart.png", Format::Pdf);
    let outcome = batch.run(&["chart.pdf"], &Options::new(Format::Docx));
    assert_eq!(outcome.code(0), Some(ErrorCode::NoText));
    assert!(!batch.path("chart.docx").exists());
}

#[test]
fn pages_become_pictures() {
    let batch = Batch::new();
    fs::write(batch.path("long.txt"), "một dòng chữ\n\n".repeat(60)).unwrap();
    batch.one("long.txt", Format::Pdf);
    let pages = batch.one("long.pdf", Format::Png);
    assert!(pages.len() > 1);
    assert_eq!(pages[0], "long-1.png");
    batch.one("notes.txt", Format::Pdf);
    assert_eq!(batch.one("notes.pdf", Format::Jpg), ["notes.jpg"]);
    let page = image::open(batch.path("notes.jpg")).unwrap();
    // A4 at 200 dots per inch, with something on it.
    assert_eq!((page.width(), page.height()), (1653, 2338));
    assert!(page.to_luma8().pixels().any(|pixel| pixel.0[0] < 100));
}

#[test]
fn sheets_keep_their_values() {
    let batch = Batch::new();
    batch.one("sales.csv", Format::Xlsx);
    assert_eq!(batch.one("sales.xlsx", Format::Csv), ["sales (1).csv"]);
    // Codes keep their zeros and text that looks like a formula stays text.
    assert_eq!(
        batch.text("sales (1).csv"),
        "\u{feff}Mã,Tên,Giá\n001,Bút,5000\n002,=1+1,12.5\n"
    );
}

#[test]
fn merging_joins_everything_in_list_order() {
    let batch = Batch::new();
    batch.one("notes.txt", Format::Pdf);
    let options = Options {
        merge: true,
        ..Options::new(Format::Pdf)
    };
    let outcome = batch.run(&["report.md", "notes.pdf", "sales.csv"], &options);
    let merged = batch.path("merged.pdf");
    assert_eq!(
        outcome.events.last(),
        Some(&Event::Merged {
            output: merged.display().to_string()
        })
    );
    // Only the joined file is saved.
    assert!(!batch.path("report.pdf").exists());
    batch.one("merged.pdf", Format::Txt);
    let text = batch.text("merged.txt");
    let at = |part: &str| text.find(part).unwrap_or_else(|| panic!("{part}: {text}"));
    assert!(at("Báo cáo") < at("Ghi chú") && at("Ghi chú") < at("Bút"));
}

#[test]
fn an_incomplete_merge_is_not_saved() {
    let batch = Batch::new();
    fs::write(batch.path("broken.docx"), "not a document").unwrap();
    let options = Options {
        merge: true,
        ..Options::new(Format::Pdf)
    };
    let outcome = batch.run(&["report.md", "broken.docx"], &options);
    assert_eq!(outcome.code(1), Some(ErrorCode::Damaged));
    assert!(matches!(
        outcome.events.last(),
        Some(Event::MergeFailed {
            code: ErrorCode::MergeIncomplete,
            ..
        })
    ));
    assert!(!batch.path("merged.pdf").exists());
}

#[test]
fn one_bad_file_does_not_stop_the_others() {
    let batch = Batch::new();
    fs::write(batch.path("broken.pdf"), "%PDF-1.7\nnonsense").unwrap();
    fs::write(batch.path("empty.md"), "").unwrap();
    fs::write(batch.path("old.doc"), "x").unwrap();
    let mut locked = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    locked.resize(2048, 0);
    fs::write(batch.path("locked.docx"), locked).unwrap();
    let names = [
        "broken.pdf",
        "empty.md",
        "old.doc",
        "locked.docx",
        "chart.png",
        "missing.md",
        "notes.txt",
        "page.html",
    ];
    let outcome = batch.run(&names, &Options::new(Format::Txt));
    let codes: Vec<_> = (0..8).map(|job| outcome.code(job)).collect();
    assert_eq!(
        codes,
        [
            Some(ErrorCode::Damaged),
            Some(ErrorCode::Empty),
            Some(ErrorCode::OfficeNeeded),
            Some(ErrorCode::Encrypted),
            Some(ErrorCode::Unsupported),
            Some(ErrorCode::ReadFailed),
            Some(ErrorCode::SameFormat),
            None
        ]
    );
    assert_eq!((outcome.summary.converted, outcome.summary.failed), (1, 7));
}

#[test]
fn stopping_halfway_keeps_only_finished_files() {
    let folder = tempfile::tempdir().unwrap();
    let jobs: Vec<Job> = (0..40)
        .map(|id| {
            let path = folder.path().join(format!("note {id}.md"));
            fs::write(&path, "# Note\n\nText\n").unwrap();
            Job {
                id,
                path: path.display().to_string(),
            }
        })
        .collect();
    let cancel = CancelToken::new();
    let stopped = AtomicU32::new(0);
    let summary =
        Converter::built_in().convert(&jobs, &Options::new(Format::Pdf), &cancel, &|event| {
            match event {
                // The user presses stop as soon as the first file is ready.
                Event::Finished { .. } => cancel.cancel(),
                Event::Failed {
                    code: ErrorCode::Cancelled,
                    ..
                } => {
                    stopped.fetch_add(1, Ordering::Relaxed);
                }
                _ => {}
            }
        });
    assert!(summary.cancelled);
    assert_eq!(summary.failed, 0);
    assert!(summary.converted >= 1 && summary.converted < 40);
    assert_eq!(summary.converted + stopped.into_inner(), 40);

    // Every file that is there is finished; nothing is half written.
    let results: Vec<_> = fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "pdf"))
        .collect();
    assert_eq!(results.len(), summary.converted as usize);
    for path in results {
        assert!(fs::read(path).unwrap().trim_ascii_end().ends_with(b"%%EOF"));
    }
}

#[test]
fn cancelling_writes_nothing() {
    let batch = Batch::new();
    let cancel = CancelToken::new();
    cancel.cancel();
    let outcome = batch.run_with(
        &["report.md", "notes.txt"],
        &Options::new(Format::Pdf),
        &cancel,
    );
    assert_eq!(outcome.code(0), Some(ErrorCode::Cancelled));
    assert_eq!(
        outcome.summary,
        Summary {
            converted: 0,
            failed: 0,
            cancelled: true
        }
    );
    assert!(!batch.path("report.pdf").exists());
}

#[test]
fn every_offered_pair_works() {
    let batch = Batch::new();
    let picture = image::open(batch.path("chart.png")).unwrap();
    for name in ["p.jpg", "p.webp", "p.bmp", "p.gif", "p.tiff"] {
        picture.to_rgb8().save(batch.path(name)).unwrap();
    }
    batch.one("report.md", Format::Pdf);
    batch.one("report.md", Format::Docx);
    batch.one("sales.csv", Format::Xlsx);
    let sources = [
        "report.md",
        "report.pdf",
        "report.docx",
        "sales.csv",
        "sales.xlsx",
        "notes.txt",
        "page.html",
        "chart.png",
        "p.jpg",
        "p.webp",
        "p.bmp",
        "p.gif",
        "p.tiff",
    ];
    for target in Format::TARGETS {
        let folder = tempfile::tempdir().unwrap();
        let options = Options {
            output_dir: Some(folder.path().display().to_string()),
            ..Options::new(target)
        };
        let names: Vec<_> = sources
            .into_iter()
            .filter(|name| {
                let extension = name.rsplit('.').next().unwrap();
                Format::from_extension(extension)
                    .unwrap()
                    .converts_to(target)
            })
            .collect();
        let outcome = batch.run(&names, &options);
        assert_eq!(outcome.summary.failed, 0, "{:?}", outcome.events);
    }
}
