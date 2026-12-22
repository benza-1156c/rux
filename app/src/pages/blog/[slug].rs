fn post(slug: &str) -> Option<(&'static str, &'static str)> {
    match slug {
        "intro" => Some((
            "Hello, Rux",
            "Rux is a Nuxt-shaped framework written in Rust. The shell owns the \
             router and the shared store; each page is compiled to its own WASM \
             module and imported lazily. This very page was loaded from \
             pkg/pages/blog_slug/blog_slug.js.",
        )),
        "wasm" => Some((
            "Chunks, explained",
            "A WASM chunk is a complete module: code, data and its own Leptos \
             runtime. Splitting per page keeps the first load small, but each \
             chunk pays for the runtime again. It pays off when pages are big or \
             rarely visited. A future version could share the runtime through \
             islands or a stable component ABI.",
        )),
        _ => None,
    }
}

#[component]
pub fn Page() -> impl IntoView {
    let slug = use_param("slug").unwrap_or_else(|| "unknown".to_string());
    let content = post(&slug);

    let slug_for_seo = slug.clone();
    let (seo_title, seo_description) = post(&slug_for_seo)
        .map(|(title, description)| {
            (format!("{title} · Rux Blog"), description.to_string())
        })
        .unwrap_or((
            "Post not found · Rux Blog".to_string(),
            "No post with that slug exists.".to_string(),
        ));
    seo! {
        title: seo_title.clone(),
        description: seo_description.clone(),
        og_type: "article",
    }

    view! {
        <section class="prose">
            <p class="kicker">"blog / " {slug.clone()}</p>
            {match content {
                Some((title, body)) => {
                    view! {
                        <h1>{title}</h1>
                        <p>{body}</p>
                    }
                        .into_any()
                }
                None => {
                    view! {
                        <h1>"Post not found"</h1>
                        <p>"No post with that slug exists."</p>
                    }
                        .into_any()
                }
            }}
            <p class="muted">
                "Param read with use_param(\"slug\"); no page reload happened."
            </p>
            <Link href="/blog">"← All posts"</Link>
        </section>
    }
}
