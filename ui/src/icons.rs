//! Line icons (paths from Lucide, ISC licence), drawn with `currentColor`.

use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Plus,
    Close,
    Check,
    Alert,
    Folder,
    Open,
    Options,
    Heart,
}

impl Icon {
    fn paths(self) -> &'static [&'static str] {
        match self {
            Self::Plus => &["M12 5v14", "M5 12h14"],
            Self::Close => &["M18 6 6 18", "m6 6 12 12"],
            Self::Check => &["M20 6 9 17l-5-5"],
            Self::Alert => &[
                "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3",
                "M12 9v4",
                "M12 17h.01",
            ],
            Self::Folder => &[
                "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z",
            ],
            Self::Open => &[
                "M15 3h6v6",
                "M10 14 21 3",
                "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
            ],
            Self::Heart => &[
                "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7z",
            ],
            Self::Options => &[
                "M20 7h-9",
                "M14 17H5",
                "M17 14a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
                "M7 4a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
            ],
        }
    }
}

#[component]
pub fn Svg(icon: Icon, #[prop(default = 18)] size: u32) -> impl IntoView {
    view! {
        <svg
            class="icon"
            width=size
            height=size
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
        >
            {icon.paths().iter().map(|d| view! { <path d=*d /> }).collect_view()}
        </svg>
    }
}
