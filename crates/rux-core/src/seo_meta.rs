//! Nuxt-style SEO metadata helpers.
//!
//! Rux is client-side rendered, so these helpers update `document.title` and
//! `<meta>` tags directly. If SSR is added later, this can be reimplemented on
//! top of `leptos_meta` without changing the page-facing API.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use leptos::prelude::*;
use web_sys::Document;

/// Declarative SEO metadata.
///
/// ```ignore
/// use_seo_meta(
///     SeoMeta::new()
///         .title("Pricing · Rux")
///         .description("Simple pricing for a tiny Rust framework.")
///         .image("/og/pricing.png"),
/// );
/// ```
#[derive(Clone, Debug, Default)]
pub struct SeoMeta {
    pub title: Option<String>,
    pub description: Option<String>,
    pub image: Option<String>,
    pub url: Option<String>,
    pub site_name: Option<String>,
    pub og_type: Option<String>,
    pub twitter_card: Option<String>,
    pub twitter_site: Option<String>,
    extra: Vec<(String, String)>,
}

impl SeoMeta {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, value: impl Into<String>) -> Self {
        self.title = Some(value.into());
        self
    }

    pub fn description(mut self, value: impl Into<String>) -> Self {
        self.description = Some(value.into());
        self
    }

    pub fn image(mut self, value: impl Into<String>) -> Self {
        self.image = Some(value.into());
        self
    }

    pub fn url(mut self, value: impl Into<String>) -> Self {
        self.url = Some(value.into());
        self
    }

    pub fn site_name(mut self, value: impl Into<String>) -> Self {
        self.site_name = Some(value.into());
        self
    }

    pub fn og_type(mut self, value: impl Into<String>) -> Self {
        self.og_type = Some(value.into());
        self
    }

    pub fn twitter_card(mut self, value: impl Into<String>) -> Self {
        self.twitter_card = Some(value.into());
        self
    }

    pub fn twitter_site(mut self, value: impl Into<String>) -> Self {
        self.twitter_site = Some(value.into());
        self
    }

    /// Adds an arbitrary `<meta name="..." content="...">`.
    pub fn meta(mut self, name: impl Into<String>, content: impl Into<String>) -> Self {
        self.extra.push((name.into(), content.into()));
        self
    }

    fn tags(&self) -> Vec<(String, String)> {
        fn push(
            tags: &mut Vec<(String, String)>,
            key: &str,
            value: Option<&String>,
        ) {
            if let Some(value) = value {
                tags.push((key.to_string(), value.clone()));
            }
        }

        let mut tags = Vec::new();
        push(&mut tags, "description", self.description.as_ref());
        push(&mut tags, "og:title", self.title.as_ref());
        push(&mut tags, "og:description", self.description.as_ref());
        push(&mut tags, "og:image", self.image.as_ref());
        push(&mut tags, "og:url", self.url.as_ref());
        push(&mut tags, "og:type", self.og_type.as_ref());
        push(&mut tags, "og:site_name", self.site_name.as_ref());
        push(&mut tags, "twitter:card", self.twitter_card.as_ref());
        push(&mut tags, "twitter:site", self.twitter_site.as_ref());
        push(&mut tags, "twitter:title", self.title.as_ref());
        push(&mut tags, "twitter:description", self.description.as_ref());
        push(&mut tags, "twitter:image", self.image.as_ref());
        tags.extend(self.extra.iter().cloned());
        tags
    }
}

thread_local! {
    static NEXT_SEO: Cell<u32> = const { Cell::new(1) };
    static PREVIOUS_TITLES: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
}

fn next_id() -> u32 {
    NEXT_SEO.with(|next| {
        let id = next.get();
        next.set(id.wrapping_add(1));
        id
    })
}

fn document() -> Option<Document> {
    web_sys::window().and_then(|window| window.document())
}

fn remember_title(id: u32) {
    if let Some(document) = document() {
        PREVIOUS_TITLES.with(|titles| {
            titles
                .borrow_mut()
                .entry(id)
                .or_insert_with(|| document.title());
        });
    }
}

fn remove_tags(document: &Document, id: u32) {
    let Some(head) = document.head() else { return };
    let selector = format!("meta[data-rux-seo='{id}']");
    let Ok(nodes) = head.query_selector_all(&selector) else {
        return;
    };
    for index in 0..nodes.length() {
        if let Some(node) = nodes.item(index) {
            if let Some(parent) = node.parent_node() {
                let _ = parent.remove_child(&node);
            }
        }
    }
}

fn apply(id: u32, meta: &SeoMeta) {
    let Some(document) = document() else { return };
    remove_tags(&document, id);

    if let Some(title) = &meta.title {
        document.set_title(title);
    }

    let Some(head) = document.head() else { return };
    for (key, content) in meta.tags() {
        let Ok(element) = document.create_element("meta") else {
            continue;
        };
        // Open Graph uses `property`, Twitter cards and normal meta use `name`.
        let attribute = if key.starts_with("og:") || key.starts_with("article:") {
            "property"
        } else {
            "name"
        };
        let _ = element.set_attribute("data-rux-seo", &id.to_string());
        let _ = element.set_attribute(attribute, &key);
        let _ = element.set_attribute("content", &content);
        let _ = head.append_child(&element);
    }
}

fn cleanup(id: u32) {
    let Some(document) = document() else { return };
    remove_tags(&document, id);
    PREVIOUS_TITLES.with(|titles| {
        if let Some(title) = titles.borrow_mut().remove(&id) {
            document.set_title(&title);
        }
    });
}

/// Applies SEO metadata for the current component, cleaning it up on unmount.
pub fn use_seo_meta(meta: SeoMeta) {
    let id = next_id();
    remember_title(id);
    apply(id, &meta);
    on_cleanup(move || cleanup(id));
}

/// Reactive version of [`use_seo_meta`]: reruns when `meta` reads signals.
pub fn use_seo_meta_reactive<F>(meta: F)
where
    F: Fn() -> SeoMeta + 'static,
{
    let id = next_id();
    remember_title(id);
    Effect::new(move |_| apply(id, &meta()));
    on_cleanup(move || cleanup(id));
}

/// Declarative, reactive syntax for SEO metadata.
///
/// The expansion uses [`use_seo_meta_reactive`], so signal reads inside the
/// values are tracked (like Nuxt's `useSeoMeta`). The closure can run more than
/// once: clone owned captured values inside the field expressions.
///
/// ```ignore
/// seo! {
///     title: "About · Rux",
///     description: "A tiny Nuxt for Rust.",
///     image: "/og/about.png",
/// }
/// ```
#[macro_export]
macro_rules! seo {
    ($($field:ident : $value:expr),* $(,)?) => {{
        $crate::use_seo_meta_reactive(move || {
            #[allow(unused_mut)]
            let mut meta = $crate::SeoMeta::new();
            $( meta = meta.$field($value); )*
            meta
        });
    }};
}
