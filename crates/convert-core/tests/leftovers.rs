//! Private documents must not stay behind in the temporary folder. In a test
//! program of its own, because the temporary folder is shared by a program.

use std::fs;

use convert_core::{CancelToken, Converter};
use convert_types::{Format, Job, Options};

#[test]
fn nothing_stays_in_the_temporary_folder() {
    let folder = tempfile::tempdir().unwrap();
    let temporary = folder.path().join("temporary");
    fs::create_dir(&temporary).unwrap();
    tempfile::env::override_temp_dir(&temporary).unwrap();

    let source = folder.path().join("private.html");
    fs::write(&source, "<p>private</p>").unwrap();
    let converter = Converter::built_in();
    let jobs = |name: &str| {
        [Job {
            id: 0,
            path: folder.path().join(name).display().to_string(),
        }]
    };
    let docx = Options::new(Format::Docx);
    converter.convert(&jobs("private.html"), &docx, &CancelToken::new(), &|_| {});

    // Merging and LibreOffice, where it is installed, both use temporary files.
    let mut options = Options::new(Format::Pdf);
    options.merge = true;
    let converter = Converter::new();
    let summary = converter.convert(
        &jobs("private.docx"),
        &options,
        &CancelToken::new(),
        &|_| {},
    );
    assert_eq!(summary.converted, 1);

    let left: Vec<_> = fs::read_dir(&temporary).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}
