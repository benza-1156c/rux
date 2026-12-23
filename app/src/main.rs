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

use app::Chrome;
use leptos::prelude::*;
use leptos_router::components::Router;
use rux_core::{use_shared_state, Store, StoreRoot};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

#[component]
fn Shell() -> impl IntoView {
    // Lives in the shell, shared by every page chunk.
    let counter = use_shared_state::<u32>("counter", || 0);
    let badge = view! {
        <span class="badge">"counter = " {move || counter.get()}</span>
    }
    .into_any();

    view! {
        <Chrome badge=badge>
            {generated::app_routes()}
        </Chrome>
    }
}

fn main() {
    console_error_panic_hook::set_once();

    // The store owns JS closures; keep it alive for the whole app lifetime.
    let store_root: &'static StoreRoot = Box::leak(Box::new(StoreRoot::new()));
    let store: Store = store_root.handle();

    let document = web_sys::window()
        .expect("browser window")
        .document()
        .expect("document");
    let root = document
        .get_element_by_id("app")
        .expect("index.html must contain <div id=\"app\">");
    root.set_inner_html("");
    let root: HtmlElement = root.unchecked_into();

    let handle = leptos::mount::mount_to(root, move || {
        provide_context(store.clone());
        view! {
            <Router>
                <Shell />
            </Router>
        }
    });
    handle.forget();

    rux_core::install_preload(generated::ROUTES);

    if let Some(body) = document.body() {
        let _ = body.set_attribute("data-rux-ready", "true");
    }
}
