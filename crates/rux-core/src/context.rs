//! Metadata handed to a page chunk by the shell.

use std::collections::HashMap;

use js_sys::Function;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};

/// Metadata handed from the shell to a page chunk at mount time.
#[derive(Clone)]
pub struct PageMeta {
    pub path: String,
    pub params: HashMap<String, String>,
    pub query: HashMap<String, String>,
    navigate: Option<Function>,
}

impl PageMeta {
    /// Client-side constructor for the hydration entry.
    pub fn new(
        path: String,
        params: HashMap<String, String>,
        query: HashMap<String, String>,
    ) -> Self {
        Self {
            path,
            params,
            query,
            navigate: None,
        }
    }

    pub fn from_js(ctx: &JsValue) -> Self {
        let field = |name: &str| {
            js_sys::Reflect::get(ctx, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
        };

        let path = field("path").as_string().unwrap_or_default();
        let params = serde_wasm_bindgen::from_value(field("params")).unwrap_or_default();
        let query = serde_wasm_bindgen::from_value(field("query")).unwrap_or_default();
        let navigate = field("navigate").dyn_into::<Function>().ok();

        Self {
            path,
            params,
            query,
            navigate,
        }
    }
}

pub fn use_page_meta() -> PageMeta {
    expect_context::<PageMeta>()
}

/// Value of a dynamic route segment, e.g. `:slug` in `/blog/:slug`.
pub fn use_param(name: &str) -> Option<String> {
    use_page_meta().params.get(name).cloned()
}

/// Value of a query string parameter, e.g. `?q=rust`.
pub fn use_query(name: &str) -> Option<String> {
    use_page_meta().query.get(name).cloned()
}

/// The current path as seen by the shell.
pub fn use_page_path() -> String {
    use_page_meta().path
}

/// Client-side navigation without a full page reload.
pub fn navigate(to: &str) {
    if let Some(meta) = use_context::<PageMeta>() {
        if let Some(navigate) = meta.navigate {
            let _ = navigate.call1(&JsValue::NULL, &JsValue::from_str(to));
            return;
        }
    }

    // Fallback when used outside the Rux shell.
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href(to);
    }
}
