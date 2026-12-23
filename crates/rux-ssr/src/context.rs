//! Page context for server rendering.

use std::collections::HashMap;

use leptos::prelude::*;

#[derive(Clone)]
pub struct PageMeta {
    pub path: String,
    pub params: HashMap<String, String>,
    pub query: HashMap<String, String>,
}

impl PageMeta {
    pub fn new(
        path: String,
        params: HashMap<String, String>,
        query: HashMap<String, String>,
    ) -> Self {
        Self { path, params, query }
    }
}

pub fn use_page_meta() -> PageMeta {
    expect_context::<PageMeta>()
}

pub fn use_param(name: &str) -> Option<String> {
    use_page_meta().params.get(name).cloned()
}

pub fn use_query(name: &str) -> Option<String> {
    use_page_meta().query.get(name).cloned()
}

pub fn use_page_path() -> String {
    use_page_meta().path
}

/// Client-side navigation is a no-op while rendering on the server.
pub fn navigate(_to: &str) {}
