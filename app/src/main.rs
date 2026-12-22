#[allow(unused_imports)]
mod generated {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/.rux/generated.rs"));
}

// rust-analyzer needs a real crate context for hover and auto-import inside
// app/src/pages. The `ide` feature lets editors enable this even when they are
// configured to analyze the wasm32 target. `rux build` never enables it.
#[cfg(any(not(target_arch = "wasm32"), feature = "ide"))]
#[allow(unused_imports)]
mod ide_pages {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/.rux/ide_pages.rs"));
}

use leptos::prelude::*;
use leptos_router::components::{A, Router};
use rux_core::{use_shared_state, Store, StoreRoot};

#[component]
fn Shell() -> impl IntoView {
    // Lives in the shell, shared by every page chunk.
    let counter = use_shared_state::<u32>("counter", || 0);

    view! {
        <Router>
            <header class="topbar">
                <span class="brand"><A href="/">"rux"</A></span>
                <nav>
                    <A href="/">"Home"</A>
                    <A href="/about">"About"</A>
                    <A href="/counter">"Shared state"</A>
                    <A href="/blog">"Blog"</A>
                </nav>
                <span class="badge">
                    "counter = " {move || counter.get()}
                </span>
            </header>

            <main>{generated::app_routes()}</main>

            <footer>
                "Rux · file router + one WASM chunk per page + shared reactive store"
            </footer>
        </Router>
    }
}

fn main() {
    console_error_panic_hook::set_once();

    // The store owns JS closures; keep it alive for the whole app lifetime.
    let store_root: &'static StoreRoot = Box::leak(Box::new(StoreRoot::new()));
    let store: Store = store_root.handle();

    mount_to_body(move || {
        provide_context(store.clone());
        view! { <Shell /> }
    });
}
