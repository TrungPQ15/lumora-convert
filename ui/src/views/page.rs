use convert_types::Format;
use leptos::html::Div;
use leptos::prelude::*;

use crate::format::{file_name, stretch, tint};
use crate::i18n::use_i18n;
use crate::state::{Status, use_desk};

/// The page everything turns into. Its index tabs choose the format; files
/// can also be dropped straight onto a tab.
#[component]
pub fn Page(page_ref: NodeRef<Div>) -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    let target = Memo::new(move |_| {
        // While files hover over a tab, the page shows what they would become.
        desk.dragging
            .get()
            .flatten()
            .unwrap_or_else(|| desk.options.with(|options| options.target))
    });
    // One sheet when everything is merged, a small pile when it is not.
    let piled = move || !desk.merging() && desk.ready().len() > 1;

    let footer = move || {
        if let Some(over) = desk.dragging.get() {
            return match over {
                Some(format) => i18n.tf("drag.target", &[("format", format.label().to_owned())]),
                None => i18n.t("drag.over"),
            };
        }
        let ready = desk.ready();
        let (mut saved, mut done, mut failed, mut left) = (0, 0, 0, 0);
        for entry in &ready {
            entry.status.with(|status| match status {
                Status::Done { outputs, .. } => {
                    done += 1;
                    saved += outputs.len();
                }
                Status::Failed { .. } => failed += 1,
                Status::Waiting | Status::Converting => left += 1,
            });
        }
        let count = |key, count: usize| i18n.tf(key, &[("count", count.to_string())]);
        if desk.running.get() {
            let args = [
                ("done", (done + failed).to_string()),
                ("total", ready.len().to_string()),
            ];
            return i18n.tf("page.progress", &args);
        }
        if let Some(path) = desk.merged.get() {
            return i18n.tf("page.merged", &[("name", file_name(&path).to_owned())]);
        }
        if saved > 0 && left > 0 {
            let args = [("saved", saved.to_string()), ("left", left.to_string())];
            return i18n.tf("page.saved_left", &args);
        }
        match (saved, failed) {
            (0, 0) => {}
            (0, _) => return count("page.failed", failed),
            (_, 0) => return count("page.saved", saved),
            _ => {
                let args = [("saved", saved.to_string()), ("failed", failed.to_string())];
                return i18n.tf("page.saved_failed", &args);
            }
        }
        match desk.entries.with(Vec::len) {
            0 => String::new(),
            all if all > ready.len() => {
                let args = [
                    ("ready", ready.len().to_string()),
                    ("skipped", (all - ready.len()).to_string()),
                ];
                i18n.tf("page.ready_skipped", &args)
            }
            all => count("page.ready", all),
        }
    };

    view! {
        <div class=move || format!("binder {}", tint(Some(target.get()))) class:piled=piled>
            <div class="page" node_ref=page_ref>
                <p class="format-name" style:font-stretch=move || format!("{}%", stretch(target.get()))>
                    {move || target.get().label()}
                </p>
                <p class="page-foot" role="status">
                    {footer}
                </p>
            </div>
            <fieldset class="tabs" disabled=desk.running>
                <legend class="sr-only">{move || i18n.t("target.label")}</legend>
                {Format::TARGETS
                    .into_iter()
                    .map(|format| {
                        view! {
                            <label
                                class=format!("tab {}", tint(Some(format)))
                                class:chosen=move || target.get() == format
                                data-format=format.extension()
                            >
                                <input
                                    type="radio"
                                    name="target"
                                    class="sr-only"
                                    prop:checked=move || {
                                        desk.options.with(|options| options.target == format)
                                    }
                                    on:change=move |_| {
                                        desk.change(|options| options.target = format)
                                    }
                                />
                                {format.label()}
                            </label>
                        }
                    })
                    .collect_view()}
            </fieldset>
        </div>
    }
}
