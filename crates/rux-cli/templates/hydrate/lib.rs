//! Generated hydration entry for the Rux SSR mode.
//!
//! It renders exactly the same tree as the SSR server
//! (`Chrome + Layout + matched page`) and hydrates `#app` instead of clearing
//! and mounting.

use std::collections::HashMap;

use app::{Chrome, Layout};
use leptos::mount::{hydrate_from, hydrate_islands};
use leptos::prelude::*;
use rux_core::{use_shared_state, PageMeta, StoreRoot};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

const ISLANDS: bool = __RUX_ISLANDS__;

/// A real split point: this function is moved out of the hydrate WASM by
/// wasm-split and loaded on demand, sharing the shell's memory/table.
#[lazy]
fn split_probe() -> u32 {
    let mut total = 0u32;
    for value in 1..=6u32 {
        total += value * value;
    }
    total
}

fn start_split_probe() {
    leptos::task::spawn_local(async move {
        let value = split_probe().await;
        if let Some(body) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.body())
        {
            let _ = body.set_attribute("data-rux-split", &value.to_string());
        }
    });
}

#[allow(unused_imports)]
mod pages {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../ssr_pages.rs"));
}
use pages::{match_route, render_page};

#[wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();

    let window = web_sys::window().expect("window");
    let document = window.document().expect("document");
    let root = document.get_element_by_id("app").expect("missing #app");
    let root: HtmlElement = root.unchecked_into();

    let path = window.location().pathname().unwrap_or_else(|_| "/".to_string());
    let search = window.location().search().unwrap_or_default();
    let query = parse_query(&search);

    let matched = match_route(&path);
    let params = matched
        .as_ref()
        .map(|matched| matched.params.clone())
        .unwrap_or_default();
    let meta = PageMeta::new(path.clone(), params, query);
    let route = RwSignal::new(route_state(&format!("{path}{search}")));
    let store_root: &'static StoreRoot = Box::leak(Box::new(StoreRoot::new()));
    let store = store_root.handle();

    if ISLANDS {
        hydrate_islands();
        // hydrate_islands() installs a fresh root owner; attach contexts to it
        // so island functions (called later by the island script) see them.
        provide_context(store.clone());
        provide_context(meta.clone());

        if let Some(body) = document.body() {
            let _ = body.set_attribute("data-rux-ready", "true");
        }
        start_split_probe();
        return;
    }

    install_navigation(route);

    let handle = hydrate_from(root, move || {
        provide_context(store.clone());

        let counter = use_shared_state::<u32>("counter", || 0);
        let badge = view! {
            <span class="badge">"counter = " {move || counter.get().to_string()}</span>
        }
        .into_any();

        view! {
            <Chrome badge=badge>
                <Layout>
                    {move || {
                        let state = route.get();
                        view! { <PageHost state=state/> }
                    }}
                </Layout>
            </Chrome>
        }
    });
    handle.forget();

    if let Some(body) = document.body() {
        let _ = body.set_attribute("data-rux-ready", "true");
    }
    start_split_probe();
}

#[derive(Clone, Debug)]
struct RouteState {
    id: Option<&'static str>,
    path: String,
    params: HashMap<String, String>,
    query: HashMap<String, String>,
}

fn route_state(url: &str) -> RouteState {
    let (path, search) = url.split_once('?').unwrap_or((url, ""));
    let matched = match_route(path);
    RouteState {
        id: matched.as_ref().map(|matched| matched.id),
        path: path.to_string(),
        params: matched.map(|matched| matched.params).unwrap_or_default(),
        query: parse_query(search),
    }
}

#[component]
fn PageHost(state: RouteState) -> impl IntoView {
    provide_context(PageMeta::new(
        state.path.clone(),
        state.params.clone(),
        state.query.clone(),
    ));

    let not_found = format!("No page matches {}.", state.path);
    state
        .id
        .and_then(render_page)
        .unwrap_or_else(|| {
            view! {
                <section class="not-found">
                    <p class="kicker">"404"</p>
                    <h1>"This route has no page."</h1>
                    <p>{not_found}</p>
                    <a href="/">"Back home"</a>
                </section>
            }
            .into_any()
        })
}

fn current_url() -> String {
    let Some(window) = web_sys::window() else {
        return "/".to_string();
    };
    let location = window.location();
    format!(
        "{}{}",
        location.pathname().unwrap_or_else(|_| "/".to_string()),
        location.search().unwrap_or_default()
    )
}

/// Intercepts same-origin anchor clicks and keeps the shell mounted, so
/// navigation behaves like an SPA after SSR hydration.
fn install_navigation(route: RwSignal<RouteState>) {
    let window = web_sys::window().expect("window");
    let document = window.document().expect("document");

    let window_for_click = window.clone();
    let click = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(
        move |event: web_sys::MouseEvent| {
            if event.default_prevented()
                || event.button() != 0
                || event.meta_key()
                || event.ctrl_key()
                || event.shift_key()
                || event.alt_key()
            {
                return;
            }
            let Some(target) = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            else {
                return;
            };
            let Ok(Some(anchor)) = target.closest("a[href]") else {
                return;
            };
            let Some(href) = anchor.get_attribute("href") else {
                return;
            };
            if !href.starts_with('/') {
                return;
            }

            event.prevent_default();
            if let Ok(history) = window_for_click.history() {
                let _ = history.push_state_with_url(&JsValue::NULL, "", Some(&href));
            }
            route.set(route_state(&href));
        },
    );
    let _ = document.add_event_listener_with_callback(
        "click",
        click.as_ref().unchecked_ref(),
    );
    click.forget();

    let pop = Closure::<dyn FnMut(web_sys::PopStateEvent)>::new(
        move |_event: web_sys::PopStateEvent| {
            route.set(route_state(&current_url()));
        },
    );
    let _ = window.add_event_listener_with_callback(
        "popstate",
        pop.as_ref().unchecked_ref(),
    );
    pop.forget();
}

fn parse_query(search: &str) -> HashMap<String, String> {
    search
        .trim_start_matches('?')
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
