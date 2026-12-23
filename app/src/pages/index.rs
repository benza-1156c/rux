#[component]
pub fn Page() -> impl IntoView {
    use_seo_meta(
        SeoMeta::new()
            .title("Rux · Nuxt-style framework for Rust")
            .description("File-based routing, one WASM chunk per page and a shared reactive store."),
    );

    view! {
        <section class="hero">
            <p class="kicker">"Rust · Leptos · WebAssembly"</p>
            <h1>
                "Nuxt, but " <span class="accent">"Rust."</span>
            </h1>
            <p class="lede">
                "File-based routes, one WASM chunk per page, and a shared reactive
                store that every chunk can read and write."
            </p>
            <div class="row">
                <Link href="/counter" class="button primary">"Try shared state"</Link>
                <Link href="/blog" class="button">"Read the blog"</Link>
            </div>

            <div class="cards">
                <article class="card">
                    <h3>"File router"</h3>
                    <p>"Drop a .rs file into app/pages and it becomes a route. Folders nest, [slug] is dynamic."</p>
                    <Link href="/about">"How it works →"</Link>
                </article>
                <article class="card">
                    <h3>"Per-page chunks"</h3>
                    <p>"Every page compiles to its own WASM module and is imported only when you navigate to it."</p>
                    <Link href="/blog/wasm">"Why chunks? →"</Link>
                </article>
                <article class="card">
                    <h3>"Shared state"</h3>
                    <p>"use_shared_state(\"counter\", || 0) works from any page. Values live in the shell and survive navigation."</p>
                    <Link href="/counter">"See the counter →"</Link>
                </article>
            </div>

            <p class="muted mt-10">
                "This page is already a separate chunk: " <code>"pkg/pages/index/index.js"</code>
            </p>

            <div class="row">
                <Button label="auto-imported component" />
                <span class="muted">{greeting()}</span>
            </div>
        </section>
    }
}
