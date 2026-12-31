//! What the window shows: the files, the target and the running batch.

use std::collections::HashSet;

use convert_types::{
    Capabilities, Engine, ErrorCode, Event, Family, Format, Job, Options, Paper, SourceFile,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

use crate::api::{self, ApiError};

const STORAGE_KEY: &str = "lumora-convert.options";

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Waiting,
    Converting,
    Done {
        outputs: Vec<String>,
        engine: Engine,
    },
    Failed {
        code: ErrorCode,
        detail: String,
    },
}

/// One source file on the desk.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: u32,
    pub file: SourceFile,
    pub status: RwSignal<Status>,
}

/// A message about the whole batch.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    MergeFailed { code: ErrorCode, detail: String },
    App(ApiError),
}

/// Everything the views share. Signals are handles, so this copies freely.
#[derive(Clone, Copy)]
pub struct Desk {
    pub entries: RwSignal<Vec<Entry>>,
    pub options: RwSignal<Options>,
    pub capabilities: RwSignal<Capabilities>,
    pub running: RwSignal<bool>,
    /// The user asked to stop, and the files being worked on are ending.
    pub stopping: RwSignal<bool>,
    pub merged: RwSignal<Option<String>>,
    pub notice: RwSignal<Option<Notice>>,
    /// The target under the pointer while files are dragged over the window;
    /// `Some(None)` when they are over the rest of it.
    pub dragging: RwSignal<Option<Option<Format>>>,
    next_id: StoredValue<u32>,
}

/// Why a file will be left out, or `None` when it will be converted.
pub fn obstacle(
    format: Option<Format>,
    options: &Options,
    capabilities: &Capabilities,
) -> Option<ErrorCode> {
    let Some(format) = format else {
        return Some(ErrorCode::Unsupported);
    };
    if format == options.target {
        // Pages that are PDF already still belong in a merged PDF.
        let included = options.merge && format == Format::Pdf;
        return (!included).then_some(ErrorCode::SameFormat);
    }
    if !format.converts_to(options.target) {
        return Some(ErrorCode::Unsupported);
    }
    let office = options.use_office && capabilities.libreoffice.is_some();
    (format.needs_office() && !office).then_some(ErrorCode::OfficeNeeded)
}

/// Whether a result lost the exact look of its source: Office files laid out
/// without LibreOffice.
pub fn is_simplified(format: Option<Format>, target: Format, engine: Engine) -> bool {
    engine == Engine::BuiltIn
        && target == Format::Pdf
        && format.is_some_and(|f| {
            f != Format::Csv
                && matches!(
                    f.family(),
                    Family::Document | Family::Sheet | Family::Slides
                )
        })
}

impl Desk {
    pub fn new() -> Self {
        Self {
            entries: RwSignal::new(Vec::new()),
            options: RwSignal::new(load_options()),
            capabilities: RwSignal::default(),
            running: RwSignal::new(false),
            stopping: RwSignal::new(false),
            merged: RwSignal::new(None),
            notice: RwSignal::new(None),
            dragging: RwSignal::new(None),
            next_id: StoredValue::new(0),
        }
    }

    /// Learn what this computer offers.
    pub fn start(self) {
        spawn_local(async move {
            if let Ok(capabilities) = api::capabilities().await {
                self.capabilities.set(capabilities);
            }
        });
    }

    pub fn obstacle(&self, entry: &Entry) -> Option<ErrorCode> {
        self.options.with(|options| {
            self.capabilities
                .with(|found| obstacle(entry.file.format, options, found))
        })
    }

    /// Files that the next batch will convert.
    pub fn ready(&self) -> Vec<Entry> {
        self.entries.with(|entries| {
            entries
                .iter()
                .filter(|entry| self.obstacle(entry).is_none())
                .cloned()
                .collect()
        })
    }

    pub fn merging(&self) -> bool {
        self.options
            .with(|options| options.merge && options.target == Format::Pdf)
    }

    /// Files the next batch works on. What is finished stays finished, so a
    /// stopped batch can go on where it was; a merge needs every file again.
    pub fn pending(&self) -> Vec<Entry> {
        let mut entries = self.ready();
        if !self.merging() {
            entries.retain(|entry| entry.status.with(|s| !matches!(s, Status::Done { .. })));
        } else if self.merged.with(Option::is_some) {
            entries.clear();
        }
        entries
    }

    /// The first file of the last batch, to show where results are.
    pub fn first_result(&self) -> Option<String> {
        self.merged.get().or_else(|| {
            self.entries.with(|entries| {
                entries.iter().find_map(|entry| {
                    entry.status.with(|status| match status {
                        Status::Done { outputs, .. } => outputs.first().cloned(),
                        _ => None,
                    })
                })
            })
        })
    }

    pub fn add(&self, files: Vec<SourceFile>) {
        if self.running.get_untracked() || files.is_empty() {
            return;
        }
        // Files already converted keep their results, unless they have to be
        // merged with the new ones.
        if self.merging() {
            self.reset();
        } else {
            self.notice.set(None);
        }
        self.entries.update(|entries| {
            let mut known: HashSet<String> = entries
                .iter()
                .map(|entry| entry.file.path.clone())
                .collect();
            for file in files {
                if known.insert(file.path.clone()) {
                    let id = self.next_id.get_value();
                    self.next_id.set_value(id + 1);
                    entries.push(Entry {
                        id,
                        file,
                        status: RwSignal::new(Status::Waiting),
                    });
                }
            }
        });
    }

    pub fn pick_files(self) {
        spawn_local(async move {
            match api::pick_files().await {
                Ok(files) => self.add(files),
                Err(error) => self.notice.set(Some(Notice::App(error))),
            }
        });
    }

    pub fn add_paths(self, paths: Vec<String>) {
        spawn_local(async move {
            match api::inspect(&paths).await {
                Ok(files) => self.add(files),
                Err(error) => self.notice.set(Some(Notice::App(error))),
            }
        });
    }

    pub fn remove(&self, id: u32) {
        self.entries
            .update(|entries| entries.retain(|entry| entry.id != id));
    }

    pub fn clear(&self) {
        self.reset();
        self.entries.set(Vec::new());
    }

    /// Change an option. Earlier results no longer match what is shown.
    pub fn change(&self, change: impl FnOnce(&mut Options)) {
        if self.running.get_untracked() {
            return;
        }
        self.options.update(change);
        self.options.with_untracked(save_options);
        self.reset();
    }

    fn reset(&self) {
        self.notice.set(None);
        self.merged.set(None);
        self.entries.with_untracked(|entries| {
            for entry in entries {
                if entry.status.with_untracked(|s| *s != Status::Waiting) {
                    entry.status.set(Status::Waiting);
                }
            }
        });
    }

    pub fn pick_folder(self) {
        spawn_local(async move {
            match api::pick_folder().await {
                Ok(Some(folder)) => self.change(|options| options.output_dir = Some(folder)),
                Ok(None) => {}
                Err(error) => self.notice.set(Some(Notice::App(error))),
            }
        });
    }

    pub fn convert(self) {
        let pending = self.pending();
        if pending.is_empty() || self.running.get_untracked() {
            return;
        }
        self.notice.set(None);
        for entry in &pending {
            entry.status.set(Status::Waiting);
        }
        self.running.set(true);
        let jobs: Vec<Job> = pending
            .iter()
            .map(|entry| Job {
                id: entry.id,
                path: entry.file.path.clone(),
            })
            .collect();
        let options = self.options.get_untracked();
        spawn_local(async move {
            let result = api::convert(&jobs, &options, move |event| self.on_event(event)).await;
            if let Err(error) = result {
                self.reset();
                self.notice.set(Some(Notice::App(error)));
            }
            self.running.set(false);
            self.stopping.set(false);
        });
    }

    fn on_event(&self, event: Event) {
        let set = |id: u32, status: Status| {
            self.entries.with_untracked(|entries| {
                if let Some(entry) = entries.iter().find(|entry| entry.id == id) {
                    entry.status.set(status);
                }
            });
        };
        match event {
            Event::Started { id } => set(id, Status::Converting),
            Event::Finished {
                id,
                outputs,
                engine,
            } => set(id, Status::Done { outputs, engine }),
            // Files the user stopped go back to waiting.
            Event::Failed {
                id,
                code: ErrorCode::Cancelled,
                ..
            } => set(id, Status::Waiting),
            Event::Failed { id, code, detail } => set(id, Status::Failed { code, detail }),
            Event::Merged { output } => self.merged.set(Some(output)),
            // The parts of a stopped merge are gone, so it starts from the top.
            Event::MergeFailed {
                code: ErrorCode::Cancelled,
                ..
            } => self.reset(),
            Event::MergeFailed { code, detail } => {
                self.notice.set(Some(Notice::MergeFailed { code, detail }));
            }
        }
    }

    /// Stop the batch. Finished files are kept, unfinished ones leave nothing
    /// behind and go back to waiting.
    pub fn cancel(self) {
        self.stopping.set(true);
        spawn_local(async move {
            if let Err(error) = api::cancel().await {
                self.stopping.set(false);
                self.notice.set(Some(Notice::App(error)));
            }
        });
    }

    pub fn open(self, path: String) {
        spawn_local(async move {
            if let Err(error) = api::open_result(&path).await {
                self.notice.set(Some(Notice::App(error)));
            }
        });
    }

    pub fn sponsor(self) {
        spawn_local(async move {
            if let Err(error) = api::open_sponsor_page().await {
                self.notice.set(Some(Notice::App(error)));
            }
        });
    }

    pub fn reveal(self, path: String) {
        spawn_local(async move {
            if let Err(error) = api::reveal_result(&path).await {
                self.notice.set(Some(Notice::App(error)));
            }
        });
    }
}

impl Default for Desk {
    fn default() -> Self {
        Self::new()
    }
}

/// The shared [`Desk`].
pub fn use_desk() -> Desk {
    expect_context::<Desk>()
}

/// The choices kept between starts. The output folder is not one of them:
/// it may be gone, and a private path should not linger in browser storage.
#[derive(Serialize, Deserialize)]
struct Saved {
    target: Format,
    merge: bool,
    use_office: bool,
    paper: Paper,
}

fn load_options() -> Options {
    let saved = storage()
        .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten())
        .and_then(|text| serde_json::from_str::<Saved>(&text).ok())
        .filter(|saved| Format::TARGETS.contains(&saved.target));
    let mut options = Options::new(Format::Pdf);
    if let Some(saved) = saved {
        options.target = saved.target;
        options.merge = saved.merge;
        options.use_office = saved.use_office;
        options.paper = saved.paper;
    }
    options
}

fn save_options(options: &Options) {
    let saved = Saved {
        target: options.target,
        merge: options.merge,
        use_office: options.use_office,
        paper: options.paper,
    };
    if let (Some(storage), Ok(text)) = (storage(), serde_json::to_string(&saved)) {
        let _ = storage.set_item(STORAGE_KEY, &text);
    }
}

pub fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(format: Format, options: &Options, office: bool) -> Option<ErrorCode> {
        let capabilities = Capabilities {
            libreoffice: office.then(|| "soffice".into()),
        };
        obstacle(Some(format), options, &capabilities)
    }

    #[test]
    fn explains_why_a_file_is_left_out() {
        let pdf = Options::new(Format::Pdf);
        assert_eq!(check(Format::Docx, &pdf, false), None);
        assert_eq!(check(Format::Pdf, &pdf, false), Some(ErrorCode::SameFormat));
        assert_eq!(
            check(Format::Doc, &pdf, false),
            Some(ErrorCode::OfficeNeeded)
        );
        assert_eq!(check(Format::Doc, &pdf, true), None);
        let sheet = Options::new(Format::Xlsx);
        assert_eq!(
            check(Format::Png, &sheet, true),
            Some(ErrorCode::Unsupported)
        );
        assert_eq!(
            obstacle(None, &pdf, &Capabilities::default()),
            Some(ErrorCode::Unsupported)
        );
    }

    #[test]
    fn a_pdf_joins_a_merge() {
        let mut options = Options::new(Format::Pdf);
        options.merge = true;
        assert_eq!(check(Format::Pdf, &options, false), None);
        options.target = Format::Png;
        assert_eq!(
            check(Format::Png, &options, false),
            Some(ErrorCode::SameFormat)
        );
    }

    #[test]
    fn switching_libreoffice_off_counts_as_missing() {
        let mut options = Options::new(Format::Pdf);
        options.use_office = false;
        assert_eq!(
            check(Format::Odt, &options, true),
            Some(ErrorCode::OfficeNeeded)
        );
    }

    #[test]
    fn marks_only_results_that_lost_their_look() {
        let mark = |format, engine| is_simplified(Some(format), Format::Pdf, engine);
        assert!(mark(Format::Docx, Engine::BuiltIn));
        assert!(!mark(Format::Docx, Engine::LibreOffice));
        assert!(!mark(Format::Md, Engine::BuiltIn));
        assert!(!mark(Format::Csv, Engine::BuiltIn));
        assert!(!is_simplified(
            Some(Format::Docx),
            Format::Md,
            Engine::BuiltIn
        ));
    }
}
