//! Convert files from a terminal, for trying the engine without the app:
//!
//! ```text
//! cargo run -p convert-core --example convert -- pdf out report.docx data.xlsx
//! ```
//!
//! `MERGE=1` joins the results into one PDF and `BUILT_IN=1` ignores
//! LibreOffice.

use std::path::PathBuf;
use std::process::ExitCode;

use convert_core::{CancelToken, Converter, inspect};
use convert_types::{Format, Job, Options};

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let target = arguments
        .next()
        .and_then(|name| Format::from_extension(&name));
    let (Some(target), Some(folder)) = (target, arguments.next()) else {
        eprintln!("usage: convert <format> <output folder> <files or folders>...");
        return ExitCode::FAILURE;
    };
    let files = inspect(&arguments.map(PathBuf::from).collect::<Vec<_>>());
    let jobs: Vec<Job> = (0..)
        .zip(&files)
        .map(|(id, file)| Job {
            id,
            path: file.path.clone(),
        })
        .collect();
    let options = Options {
        output_dir: Some(folder),
        merge: std::env::var_os("MERGE").is_some(),
        use_office: std::env::var_os("BUILT_IN").is_none(),
        ..Options::new(target)
    };
    let summary = Converter::new().convert(&jobs, &options, &CancelToken::new(), &|event| {
        println!("{event:?}");
    });
    println!("{summary:?}");
    if summary.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
