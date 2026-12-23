# Rux

A Nuxt-shaped web framework for Rust, built on [Leptos](https://leptos.dev).

Rux turns a directory of Rust files into routes and compiles **every page to its
own WebAssembly chunk**, loaded on demand, with a **shared reactive store**
across all chunks.

> Status: client-side rendering prototype. No SSR yet.

## Features

- **File-based routing** - every `.rs` file under `app/src/pages/` is a route.
- **One WASM chunk per page** - only the current route's module is imported.
- **Shared reactive store** - `use_shared_state` works from any page chunk and
  from the shell.
- **No per-page `Cargo.toml` or `src` split** - entry crates are generated in
  `app/.rux/` for you.
- **Prelude auto-imports** - framework helpers plus `components/`, `composables/` and `utils/` from `app/src`.
- **Nuxt-style SEO helpers** - `SeoMeta`, `use_seo_meta`, `use_seo_meta_reactive`.
- **Automatic Tailwind CSS** - drop in `app/tailwind.css`, nothing else.
- **Fast dev loop** - `rux dev` watches files, rebuilds only the changed page and live-reloads the browser.
- **Content-hashed chunks + hover preload** - release builds cache-bust per page and preload on link hover.

## Quick start

Prerequisites: Rust, the wasm target, `wasm-bindgen-cli` and `wasm-split-cli`.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli   # must match the wasm-bindgen version in Cargo.lock
cargo install --locked wasm_split_cli_support --features build-binary

# install the CLI (or: cargo install --path crates/rux-cli)
cargo install rux-cli

# create and run an app
rux init my-app
cd my-app
rux dev
```

Working on Rux itself instead:

```bash
# build the CLI
cargo build -p rux-cli

# generate app/.rux/ (route table + page entry crates) for rust-analyzer
./target/debug/rux prepare

# build and serve the demo (SSR by default)
./target/debug/rux dev
```

`rux build` writes everything to `dist/`; `rux serve` serves it with SPA
fallback. Install the CLI globally with `cargo install --path crates/rux-cli` if
you prefer `rux` over `./target/debug/rux`.

## Configuration

Project settings live in `app/rux.toml` (a root-level `rux.toml` also works;
`app.dir` is only read from the root file):

```toml
[dev]
port = 4173
release = false

[build]
debug = false

[ssr]
enabled = true
port = 4180
```

`rux dev` runs the SSR server by default (like Nuxt). Set `[ssr] enabled = false`
to get the SPA-only dev server. CLI flags override the file when needed
(`rux dev --port 3000`, `rux build --debug`).

`rux dev` watches `app/` and `crates/rux-core`, rebuilds the affected page (or
the shell/static files), rebuilds the SSR server, and restarts it. A warm
single-page SSR rebuild is about 6 seconds; the SPA-only loop is ~1.7 seconds.

Optional tooling:

- `wasm-opt` (Binaryen) - smaller release builds.
- Bun or npm - only for Tailwind CSS.
- Chrome/Chromium + Node 22+ - browser E2E tests.

## Project layout

This repository is the framework itself:

```
app/
  index.html          demo shell HTML
  tailwind.css        Tailwind entry
  rux.toml            app config
  src/main.rs         shell: layout, nav, store bootstrap
  src/pages/          routes
crates/
  rux-core/           framework runtime library (shared by shell + pages)
  rux-cli/            rux binary: codegen, build, dev server
editors/vscode/       editor extension
docs/                 architecture notes
public/               optional static files served at /
app/.rux/             generated (gitignored)
dist/                 build output (gitignored)
```

An app **built with** Rux does not contain `crates/` or `editors/`: those are
only for developing Rux. A user project is just:

```
my-app/
  rux.toml            optional; app/rux.toml also works
  Cargo.toml          workspace with an "app" shell member
  app/
    index.html
    tailwind.css
    src/main.rs
    src/pages/
  public/
```

## Writing a page

Create one file - `app/src/pages/pricing.rs`:

```rust
#[component]
pub fn Page() -> impl IntoView {
    view! { <h1>"Pricing"</h1> }
}
```

`rux prepare` / `rux build` then:

1. scans the pages directory,
2. generates `app/.rux/pages/pricing/{Cargo.toml,src/lib.rs}`,
3. compiles it to its own WASM chunk,
4. adds `/pricing` to the shell's route table.

No imports are needed for the framework API: generated entry points start with
`use rux_core::prelude::*;`, which re-exports the Leptos prelude plus Rux helpers
(`use_param`, `use_query`, `use_shared_state`, `Link`, `navigate`, `SeoMeta`, ...).
Your own components still use normal Rust `use` paths.

### Route conventions

| File | Route |
| --- | --- |
| `pages/index.rs` | `/` |
| `pages/about.rs` | `/about` |
| `pages/blog/index.rs` | `/blog` |
| `pages/blog/[slug].rs` | `/blog/:slug` |
| `pages/docs/[...path].rs` | `/docs/*path` |
| `pages/(admin)/dashboard.rs` | `/dashboard` |
| `pages/_components/foo.rs` | not a route |

`[name]` is a dynamic parameter, `[...name]` a catch-all, `(group)` a route
group that does not appear in the URL, and files/directories starting with `_`
or `.` are ignored. Both `app/src/pages/` and `app/pages/` are supported.

## Shared state

The shell owns a plain JS store object:

```js
store = { get, set, has, subscribe, unsubscribe, keys }
```

Every page chunk gets a handle to that same object:

```rust
let counter = use_shared_state::<u32>("counter", || 0);
counter.update(|value| *value += 1);
```

The value lives in the shell, survives navigation, and is visible to every page
and to the shell UI (the header badge in the demo).

## SEO

Nuxt-style helpers live in `rux-core`:

```rust
use_seo_meta(
    SeoMeta::new()
        .title("Pricing · Rux")
        .description("Simple pricing.")
        .image("/og/pricing.png"),
);

// reactive: reruns when signals inside change
use_seo_meta_reactive(move || {
    SeoMeta::new()
        .title(format!("{title} · Rux Blog"))
        .description(description.to_string())
        .og_type("article")
});
```

They set `document.title`, description, Open Graph and Twitter tags, and clean
up on unmount. `seo! { title: "...", description: "..." }` is the declarative,
reactive form (it uses `use_seo_meta_reactive`). The Rux editor extension
(`editors/vscode/`) completes the field names inside `seo!`.

## SSR

SSR is the default for `rux dev` (Nuxt-style). The server renders HTML with
Leptos SSR on the `[dev] port` (4173), then the per-page WASM chunk takes over
in the browser. `rux ssr` runs the same server standalone on `[ssr] port`
(4180), which is useful for production-style checks.

```bash
./target/debug/rux dev          # SSR + watch + restart on :4173
./target/debug/rux ssr          # SSR server only on :4180
```

- The server matches the route, renders the page with Leptos SSR and injects
  the HTML into the SPA template.
- `seo!` metadata is rendered into the `<head>` on the server.
- The server store snapshot is serialized into `window.__RUX_STATE__`, so the
  client store starts from the same values (e.g. `/?start=5`).
- The browser loads the generated hydration entry (`.rux/hydrate`), renders the
  same tree (`Chrome + Layout + page`) and hydrates `#app` with Leptos.
  Navigation in hydrate mode still falls back to a normal page load.
- Static assets and chunks are served by the same SSR server.

The server-side page API lives in `crates/rux-ssr` and mirrors `rux-core`, so
pages compile unchanged on both sides. The server binary is
`crates/rux-ssr-server`.

## Tailwind CSS

Tailwind is auto-detected. Add one file, `app/tailwind.css`:

```css
@import "tailwindcss" source(none);

/* scan only app sources, never target/ or dist/ */
@source "./src/**/*.rs";
@source "./index.html";
```

`rux build` / `rux dev` then runs the Tailwind CLI (`tailwindcss`, or
`bunx`/`npx @tailwindcss/cli`), writes `dist/styles.css`, and injects the
stylesheet link into the built `index.html`. There is no Rux config; the npm
dependencies live in the root `package.json` (`bun install` once).

## How it works

```
app/src/pages/**/*.rs
      │  rux codegen
      ▼
app/.rux/pages/<route>/...  generated entry crate per page
app/.rux/generated.rs      route table
app/.rux/ide_pages.rs      host-only view for rust-analyzer
      │  cargo + wasm-bindgen + wasm-opt
      ▼
dist/pkg/app/app_bg.wasm            shell (router, layout, store)
dist/pkg/pages/<route>/<route>_bg.wasm  one chunk per page
```

`rux-core` is a normal library crate: the shell enables its `host` feature
(router + chunk loader), page chunks do not, so they never compile the router.

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the page ABI, store
internals, IDE setup and design tradeoffs.

## Sizes (demo, release + `wasm-opt -Oz`)

| chunk | raw | gzip |
| --- | ---: | ---: |
| shell `app` | 277 KB | 113 KB |
| page `/` | 103 KB | 49 KB |
| page `/about` | 102 KB | 49 KB |
| page `/blog` | 106 KB | 47 KB |
| page `/blog/:slug` | 108 KB | 54 KB |
| page `/counter` | 139 KB | 60 KB |

First load is the shell plus the current page: about **162 KB gzip** for `/`.
Each page chunk carries its own Leptos runtime - see the tradeoff below.

## Testing

```bash
# router parser unit tests
cargo test -p rux-cli

# host/IDE check
cargo check -p app

# browser E2E: page chunks, shared state across navigation, remount
./target/debug/rux serve --port 4173 &
google-chrome-stable --headless=new --no-sandbox \
  --user-data-dir=/tmp/rux-chrome --remote-debugging-port=9222 about:blank &
node scripts/e2e.mjs
```

## Tradeoffs

WASM has no stable shared-library ABI, so each page chunk carries its own copy
of the Leptos runtime. First load stays small and chunks are independent, but
visiting many pages accumulates WASM instances in memory. Future options are
islands + SSR or `wasm-split`-based runtime sharing.

## Roadmap

- [x] file router, generated page crates
- [x] per-page WASM chunks
- [x] shared reactive store
- [x] client-side navigation, params and query
- [x] incremental codegen (only rewrites changed files)
- [x] `wasm-opt -Oz` in release builds
- [x] automatic Tailwind CSS pipeline
- [x] SEO meta helpers
- [x] `rux.toml` project config
- [x] watch mode / live reload
- [x] SSR (server-rendered HTML + client chunk takeover)
- [x] content-hashed chunks + preload on hover
- [x] nested layouts (default layout convention)
- [x] full hydration (SSR mode)
- [x] async SSR / Suspense
- [x] islands (island-per-page hydration)
- [x] incremental HTML streaming
- [x] runtime sharing via `wasm-split`

### What is left

These two are enhancements, not missing pieces of the core loop:

| Item | Status / why it is not done |
| --- | --- |
| Islands | Implemented as one island per page (`[ssr] islands = true`). Finer-grained islands and hydrating the shell badge are still open. |

Everything above the unchecked list is implemented and exercised by the demo,
unit tests and the browser E2E (`scripts/e2e.mjs`).

## Contributing

See [AGENTS.md](AGENTS.md) for the repository workflow and golden rules.
