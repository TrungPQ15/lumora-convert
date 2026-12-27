use leptos::html::{Div, Section, Ul};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use super::page::Page;
use super::sources::Sources;
use super::threads::Threads;
use crate::flow;
use crate::i18n::use_i18n;
use crate::icons::{Icon, Svg};
use crate::state::use_desk;

/// Sizes and scroll position that the threads are drawn from.
#[derive(Clone, Copy)]
pub struct View {
    pub stage: RwSignal<flow::Stage>,
    pub scroll: RwSignal<f64>,
}

/// The desk: files on the left, the page they become on the right.
#[component]
pub fn Stage() -> impl IntoView {
    let desk = use_desk();
    let view = View {
        stage: RwSignal::default(),
        scroll: RwSignal::new(0.0),
    };
    let stage_ref = NodeRef::<Section>::new();
    let list_ref = NodeRef::<Ul>::new();
    let page_ref = NodeRef::<Div>::new();

    Effect::new(move |_| {
        let (Some(stage), Some(list), Some(page)) =
            (stage_ref.get(), list_ref.get(), page_ref.get())
        else {
            return;
        };
        let observed = stage.clone();
        let measure = Closure::<dyn FnMut()>::new(move || {
            let origin = stage.get_bounding_client_rect();
            let list = list.get_bounding_client_rect();
            let page = page.get_bounding_client_rect();
            view.stage.set(flow::Stage {
                list_right: list.right() - origin.left(),
                list_top: list.top() - origin.top(),
                list_height: list.height(),
                page_left: page.left() - origin.left(),
                page_top: page.top() - origin.top(),
                page_width: page.width(),
                page_height: page.height(),
            });
        });
        if let Ok(observer) = web_sys::ResizeObserver::new(measure.as_ref().unchecked_ref()) {
            observer.observe(&observed);
        }
        // The stage lives as long as the window.
        measure.forget();
    });

    let is_empty = move || desk.entries.with(Vec::is_empty);
    view! {
        <section
            class="stage"
            class:dragging=move || desk.dragging.with(Option::is_some)
            node_ref=stage_ref
        >
            <Sources view list_ref />
            <Show when=is_empty>
                <Invitation />
            </Show>
            <Page page_ref />
            <Threads view />
        </section>
    }
}

/// What an empty desk says.
#[component]
fn Invitation() -> impl IntoView {
    let i18n = use_i18n();
    let desk = use_desk();
    view! {
        <div class="invitation">
            <h2>{move || i18n.t("empty.title")}</h2>
            <p>{move || i18n.t("empty.text")}</p>
            <button class="button strong" on:click=move |_| desk.pick_files()>
                <Svg icon=Icon::Plus size=18 />
                {move || i18n.t("empty.choose")}
            </button>
            <p class="hint">{move || i18n.t("privacy")}</p>
        </div>
    }
}
