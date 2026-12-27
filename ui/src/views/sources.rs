use convert_types::{ErrorCode, Format};
use leptos::html::Ul;
use leptos::prelude::*;

use super::stage::View;
use crate::flow::ROW;
use crate::format::{bytes, file_name, tint};
use crate::i18n::{describe_error, use_i18n};
use crate::icons::{Icon, Svg};
use crate::state::{Entry, Status, is_simplified, use_desk};

/// The files, as slips of paper. Only the visible ones are in the page, so a
/// folder with thousands of files scrolls as smoothly as one with five.
#[component]
pub fn Sources(view: View, list_ref: NodeRef<Ul>) -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    let rows = move || desk.entries.with(Vec::len);
    let visible = move || {
        let range = view.stage.with(|s| s.visible(rows(), view.scroll.get()));
        desk.entries.with(|entries| entries[range].to_vec())
    };
    view! {
        <ul
            class="sources"
            role="list"
            aria-label=move || i18n.t("list.label")
            node_ref=list_ref
            on:scroll=move |_| {
                if let Some(list) = list_ref.get_untracked() {
                    view.scroll.set(f64::from(list.scroll_top()));
                }
            }
        >
            <li
                class="sources-space"
                role="presentation"
                style:height=move || {
                    format!("{}px", (rows() as f64 * ROW).max(1.0))
                }
            ></li>
            <For each=visible key=|entry| entry.id let:entry>
                <Source entry view />
            </For>
        </ul>
    }
}

#[component]
fn Source(entry: Entry, view: View) -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    let Entry { id, file, status } = entry.clone();
    let name = StoredValue::new(file.name.clone());
    let index = Memo::new(move |_| {
        desk.entries
            .with(|entries| entries.iter().position(|entry| entry.id == id))
            .unwrap_or_default()
    });
    let top = move || {
        let rows = desk.entries.with(Vec::len);
        let offset = view.stage.with(|s| s.list_offset(rows));
        format!("{}px", offset + index.get() as f64 * ROW)
    };
    let format = file.format;
    let obstacle = {
        let entry = entry.clone();
        Memo::new(move |_| desk.obstacle(&entry))
    };
    let label = format.map_or_else(
        || {
            file.name
                .rsplit_once('.')
                .map_or("?".to_owned(), |(_, end)| {
                    end.chars().take(4).collect::<String>().to_uppercase()
                })
        },
        |format| format.label().to_owned(),
    );
    let place = file_name(&file.folder).to_owned();
    let size = bytes(file.size);

    let note = move || {
        let target = desk.options.with(|options| options.target);
        match status.get() {
            Status::Converting => view! {
                <span class="note">{i18n.t("file.converting")}</span>
            }
            .into_any(),
            Status::Failed { code, detail } => {
                let text = describe_error(i18n.locale.get(), code.as_str(), &detail);
                view! { <span class="note bad" title=text.clone()>{text.clone()}</span> }.into_any()
            }
            Status::Done { outputs, engine } => {
                let text = match outputs.as_slice() {
                    [] => match desk.merged.get() {
                        Some(path) => {
                            i18n.tf("page.merged", &[("name", file_name(&path).to_owned())])
                        }
                        None => i18n.t("file.collected"),
                    },
                    [one] => file_name(one).to_owned(),
                    many => i18n.tf("file.count", &[("count", many.len().to_string())]),
                };
                let simplified = is_simplified(format, target, engine);
                view! {
                    <span class="note good">{text}</span>
                    {simplified
                        .then(|| {
                            view! {
                                <span class="note" title=i18n.t("file.simplified_hint")>
                                    {i18n.t("file.simplified")}
                                </span>
                            }
                        })}
                }
                .into_any()
            }
            Status::Waiting => match obstacle.get() {
                Some(code) => {
                    let text = why(code, format, target, i18n);
                    view! { <span class="note" title=text.clone()>{text.clone()}</span> }.into_any()
                }
                None => view! {
                    <span class="note">{size.clone()}</span>
                    <span class="note place">{place.clone()}</span>
                }
                .into_any(),
            },
        }
    };
    let result = move || {
        status.with(|status| match status {
            Status::Done { outputs, .. } => outputs.first().cloned(),
            _ => None,
        })
    };

    view! {
        <li
            class=format!("source {}", tint(format))
            class:left-out=move || obstacle.get().is_some()
            class:failed=move || status.with(|s| matches!(s, Status::Failed { .. }))
            class:done=move || status.with(|s| matches!(s, Status::Done { .. }))
            style:top=top
            aria-posinset=move || (index.get() + 1).to_string()
            aria-setsize=move || desk.entries.with(Vec::len).to_string()
        >
            <span class="kind">{label}</span>
            <div class="source-text">
                <span class="source-name" title=file.path.clone()>
                    {file.name.clone()}
                </span>
                <div class="notes">{note}</div>
            </div>
            {move || match result() {
                Some(path) => {
                    let shown = file_name(&path).to_owned();
                    let (open, reveal) = (path.clone(), path);
                    let args = [("name", shown)];
                    view! {
                        <button
                            class="icon-button"
                            aria-label=i18n.tf("file.open", &args)
                            title=i18n.tf("file.open", &args)
                            on:click=move |_| desk.open(open.clone())
                        >
                            <Svg icon=Icon::Open size=16 />
                        </button>
                        <button
                            class="icon-button"
                            aria-label=i18n.tf("file.reveal", &args)
                            title=i18n.tf("file.reveal", &args)
                            on:click=move |_| desk.reveal(reveal.clone())
                        >
                            <Svg icon=Icon::Folder size=16 />
                        </button>
                    }
                        .into_any()
                }
                None => {
                    let remove = move || {
                        i18n.tf("file.remove", &[("name", name.get_value())])
                    };
                    view! {
                        <button
                            class="icon-button remove"
                            aria-label=remove
                            title=remove
                            disabled=desk.running
                            on:click=move |_| desk.remove(id)
                        >
                            <Svg icon=Icon::Close size=16 />
                        </button>
                    }
                        .into_any()
                }
            }}
        </li>
    }
}

/// Say why a file is left out, naming both formats when that helps.
fn why(code: ErrorCode, format: Option<Format>, target: Format, i18n: crate::i18n::I18n) -> String {
    match (code, format) {
        (ErrorCode::Unsupported, Some(format)) => i18n.tf(
            "file.cannot",
            &[
                ("from", format.label().to_owned()),
                ("to", target.label().to_owned()),
            ],
        ),
        _ => describe_error(i18n.locale.get(), code.as_str(), ""),
    }
}
