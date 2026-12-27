use convert_types::Format;
use leptos::prelude::*;

use super::stage::View;
use crate::flow::Thread;
use crate::format::tint;
use crate::state::{Entry, Status, use_desk};

/// Formats whose threads hint at the idea while the desk is empty.
const HINTS: [Format; 5] = [
    Format::Docx,
    Format::Xlsx,
    Format::Pptx,
    Format::Png,
    Format::Md,
];

/// One thread per file, from its slip into the page, where it becomes a line
/// of text. Purely visual: the list says the same in words.
#[component]
pub fn Threads(view: View) -> impl IntoView {
    let desk = use_desk();
    let rows = move || desk.entries.with(Vec::len);
    let visible = move || {
        let range = view.stage.with(|s| s.visible(rows(), view.scroll.get()));
        desk.entries.with(|entries| entries[range].to_vec())
    };
    view! {
        <svg class="threads" class:idle=move || rows() == 0 aria-hidden="true">
            <Show when=move || rows() == 0>
                {HINTS
                    .into_iter()
                    .enumerate()
                    .map(|(index, format)| {
                        let thread = Memo::new(move |_| {
                            view.stage.with(|s| s.thread(index, HINTS.len(), 0.0))
                        });
                        view! {
                            <g class=format!("thread hint {}", tint(Some(format)))>
                                <path class="run" d=part(thread, |t| &t.run) />
                                <path class="line" d=part(thread, |t| &t.line) />
                            </g>
                        }
                    })
                    .collect_view()}
            </Show>
            <For each=visible key=|entry| entry.id let:entry>
                <FileThread entry view />
            </For>
        </svg>
    }
}

#[component]
fn FileThread(entry: Entry, view: View) -> impl IntoView {
    let desk = use_desk();
    let id = entry.id;
    let status = entry.status;
    let format = entry.file.format;
    let thread = Memo::new(move |_| {
        let (index, rows) = desk.entries.with(|entries| {
            let index = entries.iter().position(|entry| entry.id == id);
            (index, entries.len())
        });
        view.stage
            .with(|s| s.thread(index?, rows, view.scroll.get()))
    });
    let class = move || {
        let state = status.with(|status| match status {
            Status::Converting => "converting",
            Status::Done { .. } => "done",
            Status::Failed { .. } => "cut bad",
            Status::Waiting if desk.obstacle(&entry).is_some() => "cut",
            Status::Waiting => "waiting",
        });
        format!("thread {state} {}", tint(format))
    };
    view! {
        <g class=class>
            <path class="run" d=part(thread, |t| &t.run) />
            <path class="line ghost" d=part(thread, |t| &t.line) />
            <path class="line ink" pathLength="1" d=part(thread, |t| &t.line) />
            <path class="end" d=part(thread, |t| &t.cut) />
        </g>
    }
}

/// One path of a thread, as an attribute that follows the layout.
fn part(
    thread: Memo<Option<Thread>>,
    pick: fn(&Thread) -> &String,
) -> impl Fn() -> String + Clone + Send + Sync + 'static {
    move || thread.with(|thread| thread.as_ref().map(|t| pick(t).clone()).unwrap_or_default())
}
