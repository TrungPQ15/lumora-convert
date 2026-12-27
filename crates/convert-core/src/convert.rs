//! Batches: which steps each file takes, in parallel, with progress.

use std::collections::HashMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use convert_types::{
    Capabilities, Engine, ErrorCode, Event, Family, Format, Job, Options, SourceFile, Summary,
};

use crate::error::{Error, Result};
use crate::office::{Office, temp_dir};
use crate::output::Saver;
use crate::{pdf, read, write};

/// More than this fights over memory instead of finishing sooner.
const MAX_WORKERS: usize = 4;

/// Layout is recursive, and a thread's usual stack is small.
const STACK_SIZE: usize = 32 * 1024 * 1024;

/// Most files taken from dropped folders.
const MAX_FOLDER_FILES: usize = 5_000;

/// Stops a running batch. Clones share the same switch.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(ErrorCode::Cancelled.into())
        } else {
            Ok(())
        }
    }
}

/// The engine. Create one and keep it: it remembers where LibreOffice is.
pub struct Converter {
    office: Option<Office>,
}

impl Default for Converter {
    fn default() -> Self {
        Self::new()
    }
}

/// A finished file: where its results are and what made them.
struct Done {
    outputs: Vec<PathBuf>,
    engine: Engine,
}

impl Converter {
    #[must_use]
    pub fn new() -> Self {
        Self {
            office: Office::find(),
        }
    }

    /// An engine that ignores LibreOffice even when it is installed.
    #[must_use]
    pub fn built_in() -> Self {
        Self { office: None }
    }

    #[must_use]
    pub fn capabilities(&self) -> Capabilities {
        Capabilities {
            libreoffice: self
                .office
                .as_ref()
                .map(|office| office.program().display().to_string()),
        }
    }

    /// Convert a batch and report progress. One file failing never stops the
    /// others. `on_event` is called from several threads.
    pub fn convert(
        &self,
        jobs: &[Job],
        options: &Options,
        cancel: &CancelToken,
        on_event: &(dyn Fn(Event) + Sync),
    ) -> Summary {
        let merging = options.merge && options.target == Format::Pdf;
        let parts = if merging {
            match temp_dir() {
                Ok(folder) => Some(folder),
                Err(error) => {
                    on_event(Event::MergeFailed {
                        code: error.code,
                        detail: error.detail,
                    });
                    return Summary {
                        failed: count(jobs.len()),
                        ..Summary::default()
                    };
                }
            }
        } else {
            None
        };
        let names = result_names(jobs, options);
        let next = AtomicUsize::new(0);
        let converted = AtomicU32::new(0);
        let failed = AtomicU32::new(0);
        // The PDF of each job, for the merge.
        let results: Mutex<Vec<Option<PathBuf>>> = Mutex::new(vec![None; jobs.len()]);

        let work = || {
            while let Some((index, job)) = {
                let index = next.fetch_add(1, Ordering::Relaxed);
                jobs.get(index).map(|job| (index, job))
            } {
                let result = cancel.check().and_then(|()| {
                    on_event(Event::Started { id: job.id });
                    let saver = match &parts {
                        Some(folder) => Saver::new(folder.path(), index.to_string()),
                        None => Saver::new(&names[index].0, &names[index].1),
                    };
                    let run = || self.convert_file(Path::new(&job.path), options, saver, cancel);
                    // A bug or a crafted file must not take the batch down.
                    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|panic| {
                        let detail = panic
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| panic.downcast_ref::<&str>().copied())
                            .unwrap_or_default();
                        Err(Error::new(ErrorCode::Internal, detail))
                    })
                });
                on_event(match result {
                    Ok(done) => {
                        converted.fetch_add(1, Ordering::Relaxed);
                        let mut outputs = done.outputs;
                        if merging {
                            let mut results =
                                results.lock().unwrap_or_else(PoisonError::into_inner);
                            results[index] = outputs.pop();
                            outputs.clear();
                        }
                        Event::Finished {
                            id: job.id,
                            outputs: outputs.iter().map(|p| p.display().to_string()).collect(),
                            engine: done.engine,
                        }
                    }
                    Err(error) => {
                        if error.code != ErrorCode::Cancelled {
                            failed.fetch_add(1, Ordering::Relaxed);
                        }
                        Event::Failed {
                            id: job.id,
                            code: error.code,
                            detail: error.detail,
                        }
                    }
                });
            }
        };
        let workers = thread::available_parallelism()
            .map_or(1, usize::from)
            .min(MAX_WORKERS)
            .min(jobs.len());
        thread::scope(|scope| {
            for _ in 0..workers {
                let started = thread::Builder::new()
                    .stack_size(STACK_SIZE)
                    .spawn_scoped(scope, work);
                if started.is_err() {
                    // Too many threads on this computer: do the work here.
                    work();
                }
            }
        });

        // Now, not when the app closes: a program that is ended by the system
        // never gets to clean up.
        if let Some(office) = &self.office {
            office.clean_up();
        }
        if merging && !jobs.is_empty() {
            let results = results.into_inner().unwrap_or_else(PoisonError::into_inner);
            on_event(match merge(results, &names[0].0, cancel) {
                Ok(output) => Event::Merged {
                    output: output.display().to_string(),
                },
                Err(error) => Event::MergeFailed {
                    code: error.code,
                    detail: error.detail,
                },
            });
        }
        Summary {
            converted: converted.into_inner(),
            failed: failed.into_inner(),
            cancelled: cancel.is_cancelled(),
        }
    }

    fn convert_file(
        &self,
        path: &Path,
        options: &Options,
        mut saver: Saver,
        cancel: &CancelToken,
    ) -> Result<Done> {
        let target = options.target;
        let format = format_of(path).ok_or(ErrorCode::Unsupported)?;
        if format == target {
            if options.merge && target == Format::Pdf {
                return Ok(Done {
                    outputs: vec![path.to_owned()],
                    engine: Engine::BuiltIn,
                });
            }
            return Err(ErrorCode::SameFormat.into());
        }
        if !format.converts_to(target) {
            return Err(ErrorCode::Unsupported.into());
        }

        let office = self.office.as_ref().filter(|_| options.use_office);
        let engine = if format.needs_office() {
            let office = office.ok_or(ErrorCode::OfficeNeeded)?;
            if target == Format::Pdf {
                let data = office.convert(path, "pdf", cancel)?;
                saver.save(None, target.extension(), &data)?;
            } else {
                // LibreOffice opens the old format; the usual reader and
                // writer do the rest, so every source gives the same result.
                let (modern, filter) = match format.family() {
                    Family::Slides => (Format::Pptx, "pptx:Impress MS PowerPoint 2007 XML"),
                    _ => (Format::Docx, "docx:MS Word 2007 XML"),
                };
                let data = office.convert(path, filter, cancel)?;
                if target == modern {
                    saver.save(None, target.extension(), &data)?;
                } else {
                    let folder = temp_dir()?;
                    let copy = folder.path().join(format!("source.{}", modern.extension()));
                    fs::write(&copy, data).map_err(Error::write)?;
                    built_in(&copy, modern, options, &mut saver, cancel)?;
                }
            }
            Engine::LibreOffice
        } else {
            let faithful = target == Format::Pdf
                && matches!(
                    format,
                    Format::Docx | Format::Pptx | Format::Xlsx | Format::Xls | Format::Ods
                );
            let data = match office.filter(|_| faithful) {
                Some(office) => match office.convert(path, "pdf", cancel) {
                    Ok(data) => Some(data),
                    Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
                    // The built-in engine may still manage, or knows why not.
                    Err(_) => None,
                },
                None => None,
            };
            if let Some(data) = data {
                saver.save(None, target.extension(), &data)?;
                Engine::LibreOffice
            } else {
                built_in(path, format, options, &mut saver, cancel)?;
                Engine::BuiltIn
            }
        };
        cancel.check()?;
        Ok(Done {
            outputs: saver.finish(),
            engine,
        })
    }
}

/// Read with a built-in reader and write with a built-in writer.
fn built_in(
    path: &Path,
    format: Format,
    options: &Options,
    saver: &mut Saver,
    cancel: &CancelToken,
) -> Result<()> {
    let target = options.target;
    let extension = target.extension();
    match target.family() {
        Family::Image if format == Format::Pdf => {
            pdf::pages(read::bytes(path)?, |number, total, image| {
                cancel.check()?;
                let data = write::encode_picture(image, target)?;
                // Same width for every number, so files sort in page order.
                let part = format!("{number:0width$}", width = total.to_string().len());
                saver.save((total > 1).then_some(&*part), extension, &data)
            })
        }
        Family::Image => {
            let data = write::picture(&read::bytes(path)?, target)?;
            saver.save(None, extension, &data)
        }
        Family::Sheet => {
            let workbook = read::workbook(path, format)?;
            cancel.check()?;
            if target == Format::Xlsx {
                return saver.save(None, extension, &write::xlsx(&workbook)?);
            }
            let sheets: Vec<_> = workbook
                .sheets
                .iter()
                .filter(|sheet| !sheet.rows.is_empty())
                .collect();
            for sheet in &sheets {
                let part = (sheets.len() > 1).then_some(&*sheet.name);
                saver.save(part, extension, &write::csv(sheet)?)?;
            }
            Ok(())
        }
        _ => {
            let document = read::document(path, format)?;
            cancel.check()?;
            let data = match target {
                Format::Pdf => write::pdf(&document, options.paper)?,
                Format::Docx => write::docx(&document, options.paper)?,
                Format::Html => write::html(&document, &stem(path)),
                Format::Txt => write::text(&document),
                Format::Md => return save_markdown(&document, saver),
                _ => return Err(ErrorCode::Unsupported.into()),
            };
            cancel.check()?;
            saver.save(None, extension, &data)
        }
    }
}

fn save_markdown(document: &crate::model::Document, saver: &mut Saver) -> Result<()> {
    if !write::has_pictures(document) {
        return saver.save(None, "md", &write::markdown(document, "").0);
    }
    let folder = saver.folder("images")?;
    let (text, pictures) = write::markdown(document, &folder);
    for (name, data) in &pictures {
        saver.save_inside(name, data)?;
    }
    saver.save(None, "md", &text)
}

fn merge(results: Vec<Option<PathBuf>>, folder: &Path, cancel: &CancelToken) -> Result<PathBuf> {
    cancel.check()?;
    // A merged file with a page missing is worse than none.
    let results: Vec<PathBuf> = results
        .into_iter()
        .collect::<Option<_>>()
        .ok_or(ErrorCode::MergeIncomplete)?;
    let run = || pdf::merge(results.iter().map(|path| read::bytes(path)));
    let data =
        catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Err(ErrorCode::Internal.into()))?;
    let mut saver = Saver::new(folder, "merged");
    saver.save(None, "pdf", &data)?;
    saver
        .finish()
        .pop()
        .ok_or_else(|| ErrorCode::Internal.into())
}

/// Folder and name of each result. When two sources would get the same name,
/// such as `report.docx` and `report.xlsx`, the type is added so it is clear
/// which is which.
fn result_names(jobs: &[Job], options: &Options) -> Vec<(PathBuf, String)> {
    let names: Vec<(PathBuf, String)> = jobs
        .iter()
        .map(|job| {
            let path = Path::new(&job.path);
            let folder = match &options.output_dir {
                Some(folder) => PathBuf::from(folder),
                None => path.parent().unwrap_or(Path::new(".")).to_owned(),
            };
            (folder, stem(path))
        })
        .collect();
    let key = |(folder, name): &(PathBuf, String)| (folder.clone(), name.to_lowercase());
    let mut uses: HashMap<_, u32> = HashMap::new();
    for name in &names {
        *uses.entry(key(name)).or_default() += 1;
    }
    names
        .into_iter()
        .zip(jobs)
        .map(|(name, job)| {
            let shared = uses[&key(&name)] > 1;
            match Path::new(&job.path).extension().filter(|_| shared) {
                Some(extension) => {
                    let label = extension.to_string_lossy().to_lowercase();
                    (name.0, format!("{} ({label})", name.1))
                }
                None => name,
            }
        })
        .collect()
}

/// Describe dropped files. Folders give the supported files inside them;
/// a file named directly is kept even when it is not supported, so the
/// interface can say so.
#[must_use]
pub fn inspect(paths: &[PathBuf]) -> Vec<SourceFile> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            walk(path, &mut files, 0);
        } else if let Some(file) = describe(path) {
            files.push(file);
        }
    }
    files
}

fn walk(folder: &Path, files: &mut Vec<SourceFile>, depth: usize) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        // Links can lead in a circle or out of the folder.
        .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_symlink()))
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            // Hidden files, and the lock files Office leaves next to open ones.
            !name.starts_with('.') && !name.starts_with("~$")
        })
        .collect();
    paths.sort();
    for path in paths {
        if files.len() >= MAX_FOLDER_FILES {
            return;
        }
        if path.is_dir() {
            if depth < 16 {
                walk(&path, files, depth + 1);
            }
        } else if format_of(&path).is_some() {
            files.extend(describe(&path));
        }
    }
}

fn describe(path: &Path) -> Option<SourceFile> {
    let metadata = fs::metadata(path).ok()?;
    let path = std::path::absolute(path).ok()?;
    Some(SourceFile {
        name: path.file_name()?.to_string_lossy().into_owned(),
        folder: path.parent()?.display().to_string(),
        size: metadata.len(),
        format: format_of(&path),
        path: path.display().to_string(),
    })
}

fn format_of(path: &Path) -> Option<Format> {
    Format::from_extension(path.extension()?.to_str()?)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(path: &str) -> Job {
        Job {
            id: 0,
            path: path.into(),
        }
    }

    #[test]
    fn names_tell_sources_apart() {
        let jobs = [job("/a/Report.docx"), job("/a/report.xlsx"), job("/b/x.md")];
        let names = |options: &Options| {
            result_names(&jobs, options)
                .into_iter()
                .map(|(folder, name)| format!("{}/{name}", folder.display()))
                .collect::<Vec<_>>()
        };
        let mut options = Options::new(Format::Pdf);
        assert_eq!(
            names(&options),
            ["/a/Report (docx)", "/a/report (xlsx)", "/b/x"]
        );
        options.output_dir = Some("/out".into());
        assert_eq!(names(&options)[2], "/out/x");
    }

    #[test]
    fn folders_give_supported_files_only() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir(root.join("sub")).unwrap();
        for name in [
            "b.docx",
            "a.txt",
            "x.exe",
            ".hidden.txt",
            "~$b.docx",
            "sub/c.pdf",
        ] {
            fs::write(root.join(name), "x").unwrap();
        }
        let names = |paths: &[PathBuf]| {
            inspect(paths)
                .into_iter()
                .map(|file| file.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&[root.to_owned()]), ["a.txt", "b.docx", "c.pdf"]);
        assert_eq!(names(&[root.join("x.exe")]), ["x.exe"]);
        assert_eq!(inspect(&[root.join("x.exe")])[0].format, None);
        assert!(inspect(&[root.join("missing.pdf")]).is_empty());
    }
}
