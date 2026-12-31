//! Calls into the desktop shell through Tauri's `invoke`, channels and events.

use convert_types::{Capabilities, Event, Job, Options, SourceFile, Summary};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn tauri_invoke(command: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = Channel)]
    type TauriChannel;

    #[wasm_bindgen(constructor, js_namespace = ["window", "__TAURI__", "core"], js_class = "Channel")]
    fn new() -> TauriChannel;

    #[wasm_bindgen(method, setter = onmessage)]
    fn set_onmessage(this: &TauriChannel, handler: &js_sys::Function);

    type Webview;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "webview"], js_name = getCurrentWebview, catch)]
    fn current_webview() -> Result<Webview, JsValue>;

    #[wasm_bindgen(method, js_name = onDragDropEvent)]
    fn on_drag_drop_event(this: &Webview, handler: &js_sys::Function) -> js_sys::Promise;
}

/// An error reported by the shell: `{ code, message }`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

impl ApiError {
    fn from_js(value: JsValue) -> Self {
        serde_wasm_bindgen::from_value(value.clone()).unwrap_or_else(|_| Self {
            code: "unexpected".into(),
            message: value.as_string().unwrap_or_default(),
        })
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

fn to_js<A: Serialize>(args: &A) -> ApiResult<JsValue> {
    args.serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| ApiError {
            code: "unexpected".into(),
            message: e.to_string(),
        })
}

async fn call<T: DeserializeOwned, A: Serialize>(command: &str, args: &A) -> ApiResult<T> {
    let value = tauri_invoke(command, to_js(args)?)
        .await
        .map_err(ApiError::from_js)?;
    serde_wasm_bindgen::from_value(value).map_err(|e| ApiError {
        code: "unexpected".into(),
        message: e.to_string(),
    })
}

#[derive(Serialize)]
struct NoArgs {}

#[derive(Serialize)]
struct PathArg<'a> {
    path: &'a str,
}

pub async fn capabilities() -> ApiResult<Capabilities> {
    call("capabilities", &NoArgs {}).await
}

/// Describe dropped files and the files in dropped folders.
pub async fn inspect(paths: &[String]) -> ApiResult<Vec<SourceFile>> {
    #[derive(Serialize)]
    struct Args<'a> {
        paths: &'a [String],
    }
    call("inspect", &Args { paths }).await
}

/// Ask the user to choose files; empty when they cancel.
pub async fn pick_files() -> ApiResult<Vec<SourceFile>> {
    call("pick_files", &NoArgs {}).await
}

/// Ask the user to choose a folder; `None` when they cancel.
pub async fn pick_folder() -> ApiResult<Option<String>> {
    call("pick_folder", &NoArgs {}).await
}

pub async fn convert(
    jobs: &[Job],
    options: &Options,
    mut on_event: impl FnMut(Event) + 'static,
) -> ApiResult<Summary> {
    #[derive(Serialize)]
    struct Args<'a> {
        jobs: &'a [Job],
        options: &'a Options,
    }
    let channel = TauriChannel::new();
    let handler = Closure::<dyn FnMut(JsValue)>::new(move |value: JsValue| {
        if let Ok(event) = serde_wasm_bindgen::from_value(value) {
            on_event(event);
        }
    });
    channel.set_onmessage(handler.as_ref().unchecked_ref());
    let args = to_js(&Args { jobs, options })?;
    js_sys::Reflect::set(&args, &"on_event".into(), &channel).map_err(ApiError::from_js)?;
    let result = tauri_invoke("convert", args)
        .await
        .map_err(ApiError::from_js);
    // Events travel apart from the answer and the last ones can arrive after
    // it, so the handler stays; a batch is rare and the closure is small.
    handler.forget();
    serde_wasm_bindgen::from_value(result?).map_err(|e| ApiError {
        code: "unexpected".into(),
        message: e.to_string(),
    })
}

pub async fn cancel() -> ApiResult<()> {
    call("cancel", &NoArgs {}).await
}

/// Open a result in its usual application.
pub async fn open_result(path: &str) -> ApiResult<()> {
    call("open_result", &PathArg { path }).await
}

/// Show a result in the system file manager.
pub async fn reveal_result(path: &str) -> ApiResult<()> {
    call("reveal_result", &PathArg { path }).await
}

/// Open the sponsor page in the browser.
pub async fn open_sponsor_page() -> ApiResult<()> {
    call("open_sponsor_page", &NoArgs {}).await
}

/// Files dragged over the window, with the place in CSS pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    Over { x: f64, y: f64 },
    Drop { x: f64, y: f64, paths: Vec<String> },
    Leave,
}

/// Listen for files dragged onto the window, for as long as the app runs.
pub fn on_drag(mut handler: impl FnMut(Drag) + 'static) {
    #[derive(Deserialize)]
    struct Message {
        payload: Payload,
    }
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum Payload {
        Enter {
            position: Position,
        },
        Over {
            position: Position,
        },
        Drop {
            position: Position,
            paths: Vec<String>,
        },
        Leave,
    }
    #[derive(Deserialize)]
    struct Position {
        x: f64,
        y: f64,
    }

    let Ok(webview) = current_webview() else {
        return;
    };
    // Windows reports screen pixels; macOS and Linux report CSS pixels.
    let window = web_sys::window();
    let scale = window
        .filter(|w| {
            w.navigator()
                .user_agent()
                .is_ok_and(|agent| agent.contains("Windows"))
        })
        .map_or(1.0, |w| w.device_pixel_ratio());
    let listener = Closure::<dyn FnMut(JsValue)>::new(move |value: JsValue| {
        let Ok(message) = serde_wasm_bindgen::from_value::<Message>(value) else {
            return;
        };
        handler(match message.payload {
            Payload::Enter { position } | Payload::Over { position } => Drag::Over {
                x: position.x / scale,
                y: position.y / scale,
            },
            Payload::Drop { position, paths } => Drag::Drop {
                x: position.x / scale,
                y: position.y / scale,
                paths,
            },
            Payload::Leave => Drag::Leave,
        });
    });
    let _ = webview.on_drag_drop_event(listener.as_ref().unchecked_ref());
    listener.forget();
}
