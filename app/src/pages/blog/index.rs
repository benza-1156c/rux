const POSTS: &[(&str, &str, &str)] = &[
    (
        "intro",
        "Hello, Rux",
        "A file router, per-page WASM chunks and a shared store in one small prototype.",
    ),
    (
        "wasm",
        "Chunks, explained",
        "Why each page is its own WASM module, what that costs, and when it pays off.",
    ),
];

#[component]
pub fn Page() -> impl IntoView {
    seo! {
        title: "Blog · Rux",
        description: "Notes on building a Nuxt-shaped framework in Rust.",
    }

    view! {
        <section class="prose">
            <p class="kicker">"Blog"</p>
            <h1>"Posts"</h1>
            <p>
                "The list comes from " <code>"pages/blog/index.rs"</code> ". Each post
                is served by " <code>"pages/blog/[slug].rs"</code> "."
            </p>
            <ul class="post-list">
                {POSTS
                    .iter()
                    .map(|(slug, title, description)| {
                        let href = format!("/blog/{slug}");
                        view! {
                            <li>
                                <Link href=href.clone()>
                                    <h2>{*title}</h2>
                                    <p>{*description}</p>
                                    <span class="muted">{href}</span>
                                </Link>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        </section>
    }
}
