use convert_types::Paper;
use leptos::ev;
use leptos::html::Details;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::i18n::{Locale, use_i18n};
use crate::icons::{Icon, Svg};
use crate::state::use_desk;

/// Name, files, language and options.
#[component]
pub fn Header() -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    let has_files = move || desk.entries.with(|entries| !entries.is_empty());
    view! {
        <header class="header">
            <div class="brand">
                <img src="logo.svg" alt="" width="28" height="28" />
                <h1>"Lumora Convert"</h1>
            </div>
            <Show when=has_files>
                <button
                    class="button quiet"
                    disabled=desk.running
                    on:click=move |_| desk.pick_files()
                >
                    <Svg icon=Icon::Plus size=16 />
                    {move || i18n.t("header.add")}
                </button>
                <button class="button quiet" disabled=desk.running on:click=move |_| desk.clear()>
                    {move || i18n.t("header.clear")}
                </button>
            </Show>
            <div class="header-end">
                <select
                    class="select quiet"
                    aria-label=move || i18n.t("header.language")
                    prop:value=move || i18n.locale.get().code()
                    on:change=move |event| {
                        if let Some(locale) = Locale::from_code(&event_target_value(&event)) {
                            i18n.set(locale);
                        }
                    }
                >
                    {Locale::ALL
                        .into_iter()
                        .map(|locale| {
                            view! {
                                <option
                                    value=locale.code()
                                    selected=move || i18n.locale.get() == locale
                                >
                                    {locale.label()}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
                <OptionsMenu />
            </div>
        </header>
    }
}

/// Choices most people make once.
#[component]
fn OptionsMenu() -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    let installed = move || desk.capabilities.with(|found| found.libreoffice.is_some());
    let menu = NodeRef::<Details>::new();
    let click = window_event_listener(ev::click, move |event| {
        if let Some(menu) = menu.get_untracked() {
            let inside = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
                .is_some_and(|target| menu.contains(Some(&target)));
            if !inside {
                menu.set_open(false);
            }
        }
    });
    let key = window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape"
            && let Some(menu) = menu.get_untracked().filter(|menu| menu.open())
        {
            menu.set_open(false);
            if let Ok(Some(button)) = menu.query_selector("summary") {
                let _ = button.unchecked_into::<web_sys::HtmlElement>().focus();
            }
        }
    });
    on_cleanup(move || {
        click.remove();
        key.remove();
    });
    view! {
        <details class="menu" node_ref=menu>
            <summary class="button quiet">
                <Svg icon=Icon::Options size=16 />
                {move || i18n.t("header.options")}
            </summary>
            <div class="menu-body">
                <fieldset class="setting" disabled=desk.running>
                    <legend>{move || i18n.t("options.paper")}</legend>
                    <div class="choices">
                        {[(Paper::A4, "options.a4"), (Paper::Letter, "options.letter")]
                            .into_iter()
                            .map(|(paper, key)| {
                                view! {
                                    <label class="choice">
                                        <input
                                            type="radio"
                                            name="paper"
                                            prop:checked=move || {
                                                desk.options.with(|options| options.paper == paper)
                                            }
                                            on:change=move |_| {
                                                desk.change(|options| options.paper = paper)
                                            }
                                        />
                                        <span>{move || i18n.t(key)}</span>
                                    </label>
                                }
                            })
                            .collect_view()}
                    </div>
                    <p class="hint">{move || i18n.t("options.paper_hint")}</p>
                </fieldset>
                <div class="setting">
                    <label class="check">
                        <input
                            type="checkbox"
                            aria-describedby="office-hint"
                            disabled=move || !installed() || desk.running.get()
                            prop:checked=move || {
                                installed() && desk.options.with(|options| options.use_office)
                            }
                            on:change=move |event| {
                                let on = event_target_checked(&event);
                                desk.change(|options| options.use_office = on);
                            }
                        />
                        <span>{move || i18n.t("options.office")}</span>
                    </label>
                    <p class="hint" id="office-hint">
                        {move || {
                            i18n.t(
                                if installed() {
                                    "options.office_found"
                                } else {
                                    "options.office_missing"
                                },
                            )
                        }}
                    </p>
                </div>
                <div class="setting support">
                    <button class="button" aria-describedby="support-hint" on:click=move |_| desk.sponsor()>
                        <Svg icon=Icon::Heart size=16 />
                        {move || i18n.t("support.action")}
                    </button>
                    <p class="hint" id="support-hint">{move || i18n.t("support.hint")}</p>
                </div>
            </div>
        </details>
    }
}
