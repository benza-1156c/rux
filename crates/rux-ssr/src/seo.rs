//! SEO metadata collected during an SSR pass.
//!
//! The server resets the collector before rendering a route, then injects the
//! collected tags into the HTML `<head>`.

use std::cell::RefCell;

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

    pub fn meta(mut self, name: impl Into<String>, content: impl Into<String>) -> Self {
        self.extra.push((name.into(), content.into()));
        self
    }

    pub fn tags(&self) -> Vec<(String, String)> {
        fn push(tags: &mut Vec<(String, String)>, key: &str, value: Option<&String>) {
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

    /// `<title>` plus `<meta>` tags, ready for the document head.
    pub fn head_html(&self) -> String {
        let mut html = String::new();
        if let Some(title) = &self.title {
            html.push_str(&format!("<title>{}</title>", escape(title)));
        }
        for (key, content) in self.tags() {
            let attribute = if key.starts_with("og:") || key.starts_with("article:") {
                "property"
            } else {
                "name"
            };
            html.push_str(&format!(
                "<meta {attribute}=\"{}\" content=\"{}\">",
                escape(&key),
                escape(&content)
            ));
        }
        html
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

thread_local! {
    static COLLECTED: RefCell<Vec<SeoMeta>> = const { RefCell::new(Vec::new()) };
}

pub fn reset_seo() {
    COLLECTED.with(|collected| collected.borrow_mut().clear());
}

pub fn take_seo() -> Vec<SeoMeta> {
    COLLECTED.with(|collected| std::mem::take(&mut *collected.borrow_mut()))
}

/// Collects metadata for the current SSR pass.
pub fn use_seo_meta(meta: SeoMeta) {
    COLLECTED.with(|collected| collected.borrow_mut().push(meta));
}

/// Effects do not run during SSR, so evaluate once and collect.
pub fn use_seo_meta_reactive<F>(meta: F)
where
    F: Fn() -> SeoMeta + 'static,
{
    use_seo_meta(meta());
}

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
