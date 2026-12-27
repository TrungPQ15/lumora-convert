//! The window: header, stage and action bar.

use convert_types::Format;
use leptos::prelude::*;

use crate::api::{self, Drag};
use crate::i18n::I18n;
use crate::state::Desk;
use crate::views::{Bar, Header, NoticeStrip, Stage};

#[component]
pub fn App() -> impl IntoView {
    let i18n = I18n::load();
    provide_context(i18n);
    i18n.set(i18n.locale.get_untracked());
    let desk = Desk::new();
    provide_context(desk);
    desk.start();
    api::on_drag(move |drag| match drag {
        Drag::Over { x, y } => desk.dragging.set(Some(target_at(x, y))),
        Drag::Leave => desk.dragging.set(None),
        Drag::Drop { x, y, paths } => {
            desk.dragging.set(None);
            if let Some(target) = target_at(x, y) {
                desk.change(|options| options.target = target);
            }
            desk.add_paths(paths);
        }
    });

    view! {
        <div class="window">
            <Header />
            <Stage />
            <NoticeStrip />
            <Bar />
        </div>
    }
}

/// The format tab at a point of the window.
fn target_at(x: f64, y: f64) -> Option<Format> {
    let element = web_sys::window()?
        .document()?
        .element_from_point(x as f32, y as f32)?
        .closest("[data-format]")
        .ok()??;
    Format::from_extension(&element.get_attribute("data-format")?)
}
