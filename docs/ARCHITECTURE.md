# Architecture

Rux is a file-router and build pipeline that turns Leptos page components into
independently loaded WebAssembly chunks with a shared reactive store.

## Build pipeline

```
app/src/pages/**/*.rs
      │
      │  rux prepare / rux build  (rux-cli)
      ▼
app/.rux/pages/<route>/Cargo.toml + src/lib.rs   generated entry crate
app/.rux/generated.rs                           route table for the shell
app/.rux/ide_pages.rs                           host-only module tree for rust-analyzer
app/.rux/manifest.json                          route → chunk manifest
      │
      │  cargo + wasm-bindgen + wasm-opt
      ▼
dist/pkg/app/app.js + app_bg.wasm            shell: router, layout, store
dist/pkg/pages/<route>/<route>.js + _bg.wasm one chunk per page
dist/styles.css                             Tailwind (when configured)
dist/index.html
```

`rux prepare` stops after codegen, which is all rust-analyzer needs.
`rux build` also compiles and bundles.

## Dev loop and configuration

Project settings live in `rux.toml` (root) or `app/rux.toml`; the app file
overrides dev/build settings, while `app.dir` is only read from the root file:

```toml
[app]
dir = "app"

[dev]
port = 4173
release = false

[build]
debug = false
```

CLI flags override the file. `rux dev` does an initial build, then polls the
filesystem (350 ms interval, 250 ms debounce) for changes under `app/` and
`crates/rux-core/src`. Changes are classified:

- page source → rebuild that page only, then Tailwind/static files
- `index.html` / `tailwind.css` → static files only
- `app/src/main.rs` → shell + static
- `Cargo.toml`, `rux.toml`, `rux-core` → full rebuild

The server injects a small script into HTML responses that polls
`/__rux_version` every 400 ms. The watcher bumps an `AtomicU64` after a
successful rebuild, so open browsers reload automatically. Failed builds keep
the last good output.

## Route discovery

`crates/rux-cli/src/codegen.rs` walks the pages directory and maps filesystem
segments to route segments:

| File | Route |
| --- | --- |
| `index.rs` | `/` |
| `about.rs` | `/about` |
| `blog/index.rs` | `/blog` |
| `blog/[slug].rs` | `/blog/:slug` |
| `docs/[...path].rs` | `/docs/*path` |
| `(admin)/dashboard.rs` | `/dashboard` |
| `_components/button.rs` | not a route |

Pages are sorted by specificity (static before param before catch-all), then
longer paths, before the route table is emitted.

## Generated page entry

Every page source is wrapped in a generated `cdylib`:

```rust
use rux_core::prelude::*;
use wasm_bindgen::prelude::*;

mod user_page {
    use super::*;
    include!("/absolute/path/to/app/src/pages/index.rs");
}

#[wasm_bindgen]
pub fn mount(el: web_sys::HtmlElement, ctx: wasm_bindgen::JsValue) { /* ... */ }

#[wasm_bindgen]
pub fn unmount() { /* ... */ }
```

The user file is never moved or rewritten. The wrapper lives in `app/.rux/`.

## Page ABI

The shell dynamically imports a page's ES module, initializes its WASM and
calls:

```rust
mount(element, ctx) // ctx = { store, params, query, path, navigate }
unmount()
```

`rux-core::mount_page` provides the shared `Store` and `PageMeta` to the page's
Leptos root. `unmount_page` drops the root owner, running every `on_cleanup`
callback (store subscriptions, SEO tags, ...).

Only one page is mounted per chunk instance at a time. The shell unmounts the
previous page before mounting the next one.

## Shared store

The shell owns one JS object:

```js
store = { get, set, has, subscribe, unsubscribe, keys }
```

- Rust closures implement the methods (`rux-core/src/store.rs`).
- Every page receives a handle to the *same* object through `ctx.store`.
- `use_shared_state` (`state.rs`) initializes a value, subscribes with a
  `wasm-bindgen` closure, and mirrors updates into a local Leptos signal.
- Writes go `SharedState::set → store.set → every subscriber callback`.
- Values are serialized with `serde-wasm-bindgen`, so any
  `serde::Serialize + DeserializeOwned` type works.

Subscription callbacks and store handles are kept in a thread-local registry
so Leptos `on_cleanup` closures (which must be `Send + Sync`) only capture a
numeric id.

## The `host` feature

`rux-core` is shared by the shell and the pages:

- Pages depend on it **without** `host`: no router, smaller chunks.
- The shell enables `host`: `PageView`, `leptos_router` integration and the
  chunk loader are available.

This is why `crates/rux-core` is a normal library, not a binary.

## IDE support

Page files are `include!`d, so a plain `.rs` file has no crate context of its
own and rust-analyzer cannot resolve the prelude. `rux` generates
`app/.rux/ide_pages.rs`:

```rust
use rux_core::prelude::*;

pub mod page_index {
    use super::*;
    include!("/absolute/path/to/app/src/pages/index.rs");
}
```

`app/src/main.rs` includes it for non-WASM targets, or whenever the `ide`
feature is enabled (so editors configured for wasm32 still get it):

```rust
#[cfg(any(not(target_arch = "wasm32"), feature = "ide"))]
mod ide_pages {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/.rux/ide_pages.rs"));
}
```

rust-analyzer sees every page in a real crate with the prelude and provides
hover/auto-import. WASM builds skip the module, so it costs zero bytes in the
shipped chunks.

Generated output lives in `app/.rux/` on purpose: rust-analyzer only loads files
under the crate root (`app/`), so a project-root `.rux/` is invisible to it. The
same applies to `generated.rs`.

`include!`d files are tracked by Cargo's dep-info: touching
`app/.rux/generated.rs` triggers a rebuild, so no `build.rs` is needed.

## Tailwind

If `app/tailwind.css` exists, `rux build` runs the Tailwind CLI
(`tailwindcss`, or `bunx`/`npx @tailwindcss/cli`), writes `dist/styles.css` and
injects the stylesheet link into the built `index.html`.

The demo stylesheet uses:

```css
@import "tailwindcss" source(none);
@source "./src/**/*.rs";
@source "./index.html";
```

`source(none)` disables automatic scanning, and `@source` limits it to app
sources, so `target/` and `dist/` are never scanned. Dependencies live in the
root `package.json`.

## SEO

`rux-core/src/seo_meta.rs` implements a Nuxt-style `useSeoMeta`:

- `SeoMeta` builder + `seo!` macro + `use_seo_meta_reactive`
- sets `document.title`, description, Open Graph and Twitter tags
- every generated tag is marked `data-rux-seo="<id>"`
- on unmount, tags are removed and the previous title is restored

Rust-analyzer cannot complete the custom fields inside `seo! { ... }` (a
`macro_rules!` token tree), so the demo uses the builder API:
`SeoMeta::new().title(..).description(..)`. The macro remains available as
sugar. If SSR is added later, the implementation can move to `leptos_meta`
without changing the page-facing API.

## Size profiles

Page crates and the app use:

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
```

Then `wasm-opt -Oz --strip-debug` runs on the wasm-bindgen output when
`wasm-opt` is installed.

## Libraries and third-party crates

Rust dependencies are statically linked. If a page uses `regex`, `serde`,
`image` or any other crate, that code is compiled into the page's WASM module.
There is no separate "library WASM" loaded at runtime.

Consequences:

- First visit to a page downloads its chunk, including every crate that page
  uses.
- Revisiting the same page does not download or instantiate it again: the
  browser caches the ES module and wasm-bindgen's `init` returns the existing
  instance (`if (wasm !== undefined) return wasm`).
- A different page is a different module. If two pages use the same crate, the
  crate is linked into both chunks. The build cache avoids recompiling it, but
  the browser downloads each chunk separately.
- Each page module has its own linear memory, allocator and Rust statics. A
  library's global state is **not** shared between pages. Cross-page state must
  go through the shell's shared store.
- JS dependencies follow normal browser module caching and can be shared
  across pages; only Rust/WASM code is duplicated.

Practical rules:

- Prefer wasm-compatible crates and features (target `wasm32-unknown-unknown`);
  crates that assume native threads, filesystem or sockets will fail at build
  time.
- Put a heavy dependency only in the page(s) that need it. Do not put it in the
  shell unless every page needs it.
- Measure chunk sizes after adding a dependency: `dist/pkg/pages/<route>/`.
- If a crate is huge and needed by every page, that is the case for
  `wasm-split` or islands.

## Why chunks are independent

WASM has no stable shared-library ABI in browsers. Each page chunk therefore
links its own copy of the Leptos runtime and its own memory. That keeps the
first load small and chunks isolated, but visiting many pages accumulates WASM
instances in memory. Future options:

- islands + SSR (one runtime per island, smaller units)
- `wasm-split` (one runtime, split modules sharing memory/table)
- WebAssembly Component Model with `jco`
