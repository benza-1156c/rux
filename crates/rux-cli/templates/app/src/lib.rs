//! Reusable shell pieces for Rux applications.
//!
//! This crate is compiled in two modes:
//!
//! * `csr` (default) - browser shell, used by `main.rs`.
//! * `ssr` - native server rendering, used by the `ssr` binary crate.
//!
//! `Chrome` and `NavLink` are intentionally free of `rux-core`, so the SSR
//! build does not pull in the browser runtime.

use leptos::prelude::*;

mod layouts {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/.rux/layouts.rs"));
}
pub use layouts::default::Layout;

/// A link that uses client-side navigation in the browser shell and a plain
/// anchor on the server.
#[component]
pub fn NavLink(
    href: &'static str,
    children: Children,
) -> impl IntoView {
    #[cfg(feature = "csr")]
    {
        let navigate = leptos_router::hooks::use_navigate();
        view! {
            <a href=href on:click=move |event| {
                event.prevent_default();
                navigate(href, Default::default());
            }>{children()}</a>
        }
    }

    #[cfg(not(feature = "csr"))]
    {
        view! { <a href=href>{children()}</a> }
    }
}

/// Header/nav/footer shared by the browser shell and the SSR renderer.
#[component]
pub fn Chrome(
    children: Children,
    /// Optional header badge (the browser passes a reactive one).
    #[prop(optional)]
    badge: Option<AnyView>,
) -> impl IntoView {
    let badge = badge.unwrap_or_else(|| {
        view! { <span class="badge">"counter = 0"</span> }.into_any()
    });

    view! {
        <header class="topbar">
            <span class="brand"><NavLink href="/">"rux"</NavLink></span>
            <nav>
                <NavLink href="/">"Home"</NavLink>
                <NavLink href="/about">"About"</NavLink>
                <NavLink href="/counter">"Shared state"</NavLink>
                <NavLink href="/async-demo">"Async"</NavLink>
                <NavLink href="/blog">"Blog"</NavLink>
            </nav>
            {badge}
        </header>

        <main>{children()}</main>

        <footer>
            "Rux · file router + one WASM chunk per page + shared reactive store"
        </footer>
    }
}
