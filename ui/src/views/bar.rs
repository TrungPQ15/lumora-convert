use convert_types::Format;
use leptos::prelude::*;

use crate::format::file_name;
use crate::i18n::{describe_error, use_i18n};
use crate::icons::{Icon, Svg};
use crate::state::{Notice, Status, use_desk};

/// Where results go, whether they are joined, and the button that starts.
#[component]
pub fn Bar() -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    let folder = move || desk.options.with(|options| options.output_dir.clone());
    let choice = move || {
        if folder().is_some() {
            "folder"
        } else {
            "beside"
        }
    };
    let label = move || {
        let count = desk.pending().len();
        let format = desk
            .options
            .with(|options| options.target.label().to_owned());
        if count < 2 {
            i18n.tf("bar.convert", &[("format", format)])
        } else if desk.merging() {
            i18n.tf("bar.merge_many", &[("count", count.to_string())])
        } else {
            i18n.tf(
                "bar.convert_many",
                &[("count", count.to_string()), ("format", format)],
            )
        }
    };
    let show = move |path: String, class| {
        view! {
            <button class=class on:click=move |_| desk.reveal(path.clone())>
                <Svg icon=Icon::Folder size=18 />
                {i18n.t("bar.show")}
            </button>
        }
    };
    let actions = move || {
        if desk.running.get() {
            let text = move || {
                i18n.t(if desk.stopping.get() {
                    "bar.stopping"
                } else {
                    "bar.stop"
                })
            };
            return view! {
                <button class="button" disabled=desk.stopping on:click=move |_| desk.cancel()>
                    {text}
                </button>
            }
            .into_any();
        }
        let Some(path) = desk.first_result() else {
            return view! {
                <button
                    class="button strong"
                    disabled=move || desk.pending().is_empty()
                    on:click=move |_| desk.convert()
                >
                    {label}
                </button>
            }
            .into_any();
        };
        let pending = desk.pending();
        let waiting = pending
            .iter()
            .any(|entry| entry.status.with(|s| *s == Status::Waiting));
        if waiting {
            // Stopped halfway, or files were added since.
            let rest = [("count", pending.len().to_string())];
            view! {
                {show(path, "button")}
                <button class="button strong" on:click=move |_| desk.convert()>
                    {i18n.tf("bar.convert_rest", &rest)}
                </button>
            }
            .into_any()
        } else if pending.is_empty() {
            view! {
                <button class="button" on:click=move |_| desk.clear()>
                    {i18n.t("bar.restart")}
                </button>
                {show(path, "button strong")}
            }
            .into_any()
        } else {
            view! {
                <button class="button" on:click=move |_| desk.convert()>
                    {i18n.t("bar.retry")}
                </button>
                {show(path, "button strong")}
            }
            .into_any()
        }
    };

    view! {
        <footer class="bar">
            <label class="field">
                <span>{move || i18n.t("bar.save_to")}</span>
                <select
                    class="select"
                    disabled=desk.running
                    title=move || folder().unwrap_or_default()
                    prop:value=choice
                    on:change=move |event| {
                        match event_target_value(&event).as_str() {
                            "beside" => desk.change(|options| options.output_dir = None),
                            "choose" => {
                                desk.pick_folder();
                                // Until a folder is chosen, nothing has changed.
                                desk.options.notify();
                            }
                            _ => {}
                        }
                    }
                >
                    <option value="beside" selected=move || choice() == "beside">
                        {move || i18n.t("bar.beside")}
                    </option>
                    {move || {
                        folder()
                            .map(|path| {
                                view! {
                                    <option value="folder" selected=true>
                                        {file_name(&path).to_owned()}
                                    </option>
                                }
                            })
                    }}
                    <option value="choose">{move || i18n.t("bar.choose")}</option>
                </select>
            </label>
            <Show when=move || desk.options.with(|options| options.target == Format::Pdf)>
                <label class="check">
                    <input
                        type="checkbox"
                        disabled=desk.running
                        prop:checked=move || desk.options.with(|options| options.merge)
                        on:change=move |event| {
                            let on = event_target_checked(&event);
                            desk.change(|options| options.merge = on);
                        }
                    />
                    <span>{move || i18n.t("bar.merge")}</span>
                </label>
            </Show>
            <div class="bar-end">{actions}</div>
        </footer>
    }
}

/// A problem with the batch as a whole.
#[component]
pub fn NoticeStrip() -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    let text = move |notice: Notice| {
        let locale = i18n.locale.get();
        match notice {
            Notice::MergeFailed { code, detail } => {
                let reason = describe_error(locale, code.as_str(), &detail);
                i18n.tf("notice.merge_failed", &[("reason", reason)])
            }
            Notice::App(error) => describe_error(locale, &error.code, &error.message),
        }
    };
    view! {
        <div role="alert">
            {move || {
                desk.notice
                    .get()
                    .map(|notice| {
                        view! {
                            <div class="notice">
                                <Svg icon=Icon::Alert size=18 />
                                <p>{text(notice)}</p>
                                <button
                                    class="icon-button"
                                    aria-label=i18n.t("notice.close")
                                    title=i18n.t("notice.close")
                                    on:click=move |_| desk.notice.set(None)
                                >
                                    <Svg icon=Icon::Close size=16 />
                                </button>
                            </div>
                        }
                    })
            }}
        </div>
    }
}
