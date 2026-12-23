//! Preloads page chunks when the pointer hovers a link.

use js_sys::Function;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::{Element, MouseEvent};

/// Installs one document-level `mouseover` listener.
///
/// `routes` is the generated `(pattern, chunk)` table, e.g.
/// `("/blog/:slug", "/pkg/pages/blog_slug/blog_slug.js")`.
pub fn install_preload(routes: &'static [(&'static str, &'static str)]) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };

    let listener = Closure::<dyn FnMut(MouseEvent)>::new(move |event: MouseEvent| {
        let Some(target) = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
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
        let path = href.split(['?', '#']).next().unwrap_or(&href);
        if let Some(chunk) = match_route(routes, path) {
            preload_chunk(chunk);
        }
    });

    let _ = document
        .add_event_listener_with_callback("mouseover", listener.as_ref().unchecked_ref());
    // Lives for the whole app lifetime.
    listener.forget();
}

fn preload_chunk(url: &str) {
    let import = Function::new_with_args("url", "return import(url).catch(() => {})");
    let _ = import.call1(&JsValue::NULL, &JsValue::from_str(url));
}

fn match_route(
    routes: &'static [(&'static str, &'static str)],
    path: &str,
) -> Option<&'static str> {
    let parts: Vec<&str> = path
        .trim_end_matches('/')
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();

    routes.iter().find_map(|(pattern, chunk)| {
        let pattern_parts: Vec<&str> = pattern
            .trim_matches('/')
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        if matches(&pattern_parts, &parts) {
            Some(*chunk)
        } else {
            None
        }
    })
}

fn matches(pattern: &[&str], parts: &[&str]) -> bool {
    for (index, segment) in pattern.iter().enumerate() {
        if segment.starts_with('*') {
            return parts.len() >= index;
        }
        if index >= parts.len() {
            return false;
        }
        if !segment.starts_with(':') && *segment != parts[index] {
            return false;
        }
    }
    pattern.len() == parts.len()
}
