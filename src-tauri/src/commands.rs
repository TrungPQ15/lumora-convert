//! Commands the interface can call. They only pass data on; conversion rules
//! live in `convert-core`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use convert_core::{CancelToken, Converter};
use convert_types::{Capabilities, Event, Format, Job, Options, SourceFile, Summary};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::oneshot;

/// An error the interface can translate by its `code`.
#[derive(Debug, Serialize)]
pub struct CommandError {
    pub code: &'static str,
    pub message: String,
}

pub type CommandResult<T> = Result<T, CommandError>;

impl CommandError {
    fn new(code: &'static str, message: impl ToString) -> Self {
        Self {
            code,
            message: message.to_string(),
        }
    }
}

/// What the app remembers while it is open.
pub struct Session {
    converter: Arc<Converter>,
    batch: Mutex<Batch>,
    /// Files made since the app started: the only ones it opens on request.
    results: Mutex<HashSet<PathBuf>>,
}

#[derive(Default)]
struct Batch {
    running: Option<CancelToken>,
    close_when_done: bool,
}

impl Session {
    pub fn new() -> Self {
        Self {
            converter: Arc::new(Converter::new()),
            batch: Mutex::default(),
            results: Mutex::default(),
        }
    }

    /// Start a batch, unless one is running.
    fn start(&self) -> CommandResult<CancelToken> {
        let mut batch = lock(&self.batch);
        if batch.running.is_some() {
            return Err(CommandError::new("busy", "a batch is already running"));
        }
        let cancel = CancelToken::new();
        batch.running = Some(cancel.clone());
        Ok(cancel)
    }

    /// End the batch, and tell whether the window waits to close.
    fn end(&self) -> bool {
        let mut batch = lock(&self.batch);
        batch.running = None;
        batch.close_when_done
    }

    fn cancel(&self) {
        if let Some(cancel) = &lock(&self.batch).running {
            cancel.cancel();
        }
    }

    /// Stop the batch before the window closes. Returns whether one runs.
    pub fn stop_and_close(&self) -> bool {
        self.cancel();
        let mut batch = lock(&self.batch);
        batch.close_when_done = batch.running.is_some();
        batch.close_when_done
    }

    fn remember(&self, event: &Event) {
        let mut results = lock(&self.results);
        match event {
            Event::Finished { outputs, .. } => results.extend(outputs.iter().map(PathBuf::from)),
            Event::Merged { output } => {
                results.insert(PathBuf::from(output));
            }
            _ => {}
        }
    }

    /// The path of a result that still exists.
    fn result(&self, path: String) -> CommandResult<PathBuf> {
        let path = PathBuf::from(path);
        if !lock(&self.results).contains(&path) {
            return Err(CommandError::new("not_a_result", path.display()));
        }
        if !path.exists() {
            return Err(CommandError::new("not_found", path.display()));
        }
        Ok(path)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command(rename_all = "snake_case")]
pub fn capabilities(session: State<'_, Session>) -> Capabilities {
    session.converter.capabilities()
}

/// Describe dropped files and the files in dropped folders.
#[tauri::command(rename_all = "snake_case")]
pub async fn inspect(paths: Vec<PathBuf>) -> CommandResult<Vec<SourceFile>> {
    tauri::async_runtime::spawn_blocking(move || convert_core::inspect(&paths))
        .await
        .map_err(|e| CommandError::new("unexpected", e))
}

/// Let the user choose files; empty when they cancel.
#[tauri::command(rename_all = "snake_case")]
pub async fn pick_files(app: AppHandle) -> CommandResult<Vec<SourceFile>> {
    let extensions: Vec<&str> = Format::ALL
        .iter()
        .flat_map(|f| f.extensions())
        .copied()
        .collect();
    let (tx, rx) = oneshot::channel();
    app.dialog()
        .file()
        .add_filter("Documents, sheets and images", &extensions)
        .pick_files(move |files| {
            let _ = tx.send(files);
        });
    let files = rx.await.map_err(|e| CommandError::new("dialog", e))?;
    let paths = files
        .unwrap_or_default()
        .into_iter()
        .map(FilePath::into_path)
        .collect::<Result<_, _>>()
        .map_err(|e| CommandError::new("dialog", e))?;
    inspect(paths).await
}

/// Let the user choose a folder; `None` when they cancel.
#[tauri::command(rename_all = "snake_case")]
pub async fn pick_folder(app: AppHandle) -> CommandResult<Option<String>> {
    let (tx, rx) = oneshot::channel();
    app.dialog().file().pick_folder(move |folder| {
        let _ = tx.send(folder);
    });
    rx.await
        .map_err(|e| CommandError::new("dialog", e))?
        .map(|folder| {
            folder
                .into_path()
                .map(|path| path.display().to_string())
                .map_err(|e| CommandError::new("dialog", e))
        })
        .transpose()
}

/// Convert a batch and stream its progress.
#[tauri::command(rename_all = "snake_case")]
pub async fn convert(
    window: WebviewWindow,
    session: State<'_, Session>,
    jobs: Vec<Job>,
    options: Options,
    on_event: Channel<Event>,
) -> CommandResult<Summary> {
    let cancel = session.start()?;
    let converter = session.converter.clone();
    let events = Arc::new(Mutex::new(Vec::new()));
    let collected = events.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        converter.convert(&jobs, &options, &cancel, &|event| {
            lock(&collected).push(event.clone());
            // The window may be gone; the files still matter.
            let _ = on_event.send(event);
        })
    })
    .await;
    for event in lock(&events).iter() {
        session.remember(event);
    }
    if session.end() {
        let _ = window.destroy();
    }
    result.map_err(|e| CommandError::new("unexpected", e))
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel(session: State<'_, Session>) {
    session.cancel();
}

/// Open a result in its usual application.
#[tauri::command(rename_all = "snake_case")]
pub async fn open_result(session: State<'_, Session>, path: String) -> CommandResult<()> {
    let path = session.result(path)?;
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| CommandError::new("opener", e))
}

/// Show a result in the system file manager.
#[tauri::command(rename_all = "snake_case")]
pub async fn reveal_result(session: State<'_, Session>, path: String) -> CommandResult<()> {
    let path = session.result(path)?;
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(|e| CommandError::new("opener", e))
}

/// The only web page the app can open. It is fixed here, so the interface cannot ask for another address.
const SPONSOR_PAGE: &str = "https://github.com/sponsors/TrungPQ15";

/// Open the sponsor page in the browser. The app hands over the address and sends nothing itself.
#[tauri::command(rename_all = "snake_case")]
pub async fn open_sponsor_page() -> CommandResult<()> {
    tauri_plugin_opener::open_url(SPONSOR_PAGE, None::<&str>)
        .map_err(|e| CommandError::new("browser", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use convert_types::Engine;

    #[test]
    fn only_one_batch_runs_at_a_time() {
        let session = Session::new();
        let cancel = session.start().unwrap();
        assert_eq!(session.start().unwrap_err().code, "busy");
        session.cancel();
        assert!(cancel.is_cancelled());
        assert!(!session.end());
        assert!(session.start().is_ok());
    }

    #[test]
    fn closing_waits_for_a_running_batch() {
        let session = Session::new();
        assert!(!session.stop_and_close());
        let cancel = session.start().unwrap();
        assert!(session.stop_and_close());
        assert!(cancel.is_cancelled());
        assert!(session.end());
    }

    #[test]
    fn opens_results_and_nothing_else() {
        let session = Session::new();
        let here = file!().to_owned();
        assert_eq!(
            session.result(here).unwrap_err().code,
            "not_a_result",
            "a path from the interface is not trusted"
        );
        session.remember(&Event::Finished {
            id: 1,
            outputs: vec!["/missing/a.pdf".into()],
            engine: Engine::BuiltIn,
        });
        let error = session.result("/missing/a.pdf".into()).unwrap_err();
        assert_eq!(error.code, "not_found");
        assert_eq!(
            serde_json::to_value(&error).unwrap()["message"],
            "/missing/a.pdf"
        );
    }
}
