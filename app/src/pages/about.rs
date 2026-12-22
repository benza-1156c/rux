#[component]
pub fn Page() -> impl IntoView {
    seo! {
        title: "About Rux",
        description: "How Rux turns a file tree into per-page WASM chunks with shared reactive state.",
    }

    view! {
        <section class="prose">
            <p class="kicker">"About Rux"</p>
            <h1>"A tiny Nuxt for Rust."</h1>
            <p>
                "Rux is a prototype framework built on Leptos. The shell is one WASM
                module; every file in " <code>"app/pages"</code> " is compiled into
                its own WASM module and loaded on demand."
            </p>
            <h2>"The pieces"</h2>

            <ul>
                <li><strong>"File router"</strong>" - pages/index.rs → /, pages/about.rs → /about, pages/blog/[slug].rs → /blog/:slug"</li>
                <li><strong>"Chunking"</strong>" - the shell imports a page's ES module only when the route mounts."</li>
                <li><strong>"Shared store"</strong>" - a JS object owned by the shell, with get/set/subscribe. Pages hold a handle to the same object."</li>
                <li><strong>"Reactive bridge"</strong>" - use_shared_state subscribes with a wasm-bindgen closure and updates a local Leptos signal."</li>
            </ul>
            <h2>"Why separate chunks?"</h2>
            <p>
                "The initial download stays small: you ship the shell plus the page
                you are on. The tradeoff is that each chunk carries its own copy of
                the Leptos runtime, because WASM has no stable shared library ABI."
            </p>
            <p class="muted">"Client-side rendering only in this prototype - no SSR yet."</p>
            <Link href="/">"← Back home"</Link>
        </section>
    }
}
