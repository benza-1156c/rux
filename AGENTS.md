# AGENTS.md

Notes for AI agents and contributors working **on Rux itself** (not on an app
built with Rux).

## Mental model

Rux is two things at once:

1. **A framework/toolchain** in `crates/` (`rux-core`, `rux-ssr`, `rux-cli`).
2. **A demo application** in `app/` that uses it.

An app **built with** Rux never contains `crates/`, `editors/` or `docs/`. Those
exist only in this repository. A user project is roughly:

```
my-app/
  rux.toml or app/rux.toml
  Cargo.toml            # workspace with an "app" shell member
  app/
    index.html
    tailwind.css        # optional, enables the Tailwind pipeline
    src/main.rs         # shell: layout, store bootstrap, router
    src/pages/          # routes
  public/               # optional static files served at /
```

## Repository map

| Path | Role |
| --- | --- |
| `crates/rux-core/` | Browser runtime: JS-backed store, reactive bridge, page mount ABI, page context, `Link`, SEO DOM, `PageView` (host feature) |
| `crates/rux-ssr/` | Server runtime for Leptos SSR: JSON store, server `use_shared_state`, `PageMeta`, plain-anchor `Link`, SEO collector |
| `crates/rux-cli/` | `rux` binary: file-router codegen, chunk builder, dev server, watch loop, Tailwind runner, config |
| `crates/rux-cli/templates/ssr-server/` | Template for the generated native SSR server |
| `app/` | Demo shell + pages. `app/src/main.rs` is the browser entry, `app/src/lib.rs` has `Chrome`/`NavLink` |
| `app/src/pages/` | Routes (the normal place for user code) |
| `app/src/components/`, `app/src/composables/`, `app/src/utils/` | Auto-imported user code |
| `app/.rux/` | Generated: page entry crates, route tables, IDE view, SSR pages/server, manifest. Never edit |
| `dist/` | Build output. Never edit |
| `editors/vscode/` | Rux editor extension (`seo!` field completion, snippets) |
| `docs/ARCHITECTURE.md` | Deep design notes |
| `scripts/e2e.mjs` | Browser E2E over Chrome DevTools Protocol |

## Three build modes

Rux supports three Leptos modes. They are separate Cargo invocations; do not
enable `csr` and `ssr` together.

### 1. CSR / SPA (per-page WASM chunks)

- `app` feature: `csr` (default)
- Runtime: `rux-core`
- Each page is its own WASM chunk in `app/.rux/pages/<id>/`.
- `rux-core::PageView` (behind `host`) dynamically imports a chunk, calls
  `mount(el, ctx)` / `unmount()`, and unmounts it on navigation.
- Shared state is a JS object owned by the shell; page chunks hold handles to
  the same object.

### 2. SSR (default for `rux dev`)

- `app` feature: `ssr`
- Runtime: `rux-ssr`, aliased as `rux_core` inside the generated server.
- The native server is generated at `app/.rux/ssr-server/` from
  `crates/rux-cli/templates/ssr-server/`.
- It matches the route, renders `Chrome + page` with Leptos SSR, injects HTML
  and SEO into `dist/index.html`, and serves the SPA chunks.
- The browser chunk then takes over `#app` (CSR takeover, not hydration).
- The server store is serialized as `window.__RUX_STATE__`; `StoreRoot` on the
  client restores it.
- `rux dev` watches, rebuilds and restarts the SSR server automatically.
- `rux ssr` runs the SSR server standalone on `[ssr] port`.

### 3. Hydrate

Reserved for full hydration/islands. Not implemented yet. `rux-core` does not
currently need a hydrate feature for the takeover mode.

## Generated artifacts

`rux prepare` (and every build) writes, under `app/.rux/`:

- `pages/<id>/Cargo.toml` + `src/lib.rs` - one `cdylib` per route. The lib
  `include!`s the real page file and exports `mount`/`unmount`.
- `generated.rs` - Leptos Router route table for the browser shell.
- `ide_pages.rs` - host-only module tree used by rust-analyzer.
- `auto_imports.rs` - module tree + glob re-exports for `components/`,
  `composables/` and `utils/`.
- `ssr_pages.rs` - server route matcher + `render_page(id)` dispatch.
- `ssr-server/` - native SSR server crate.
- `manifest.json` - route -> chunk manifest.

Files are written only when their content changes (`write_if_changed`), which is
what keeps incremental rebuilds fast.

## Page conventions

- A page is `#[component] pub fn Page() -> impl IntoView`.
- Page files need no imports: generated entry points and the IDE view inject
  `rux_core::prelude::*` (Leptos prelude + Rux helpers).
- `[name]` = dynamic param, `[...name]` = catch-all, `(group)` = route group,
  leading `_`/`.` = not a route.
- `app/src/pages` and `app/pages` are both accepted.

## Shared state

- Client: `Store` wraps a JS object (`get/set/has/subscribe/unsubscribe/keys`).
  `use_shared_state` subscribes with a wasm-bindgen closure and mirrors updates
  into a Leptos signal.
- Server: `Store` wraps `Arc<Mutex<HashMap<String, serde_json::Value>>>`.
  Subscriptions are unnecessary during one render pass.
- Do not create a second store. Cross-chunk state must go through the shell's
  store.
- Each page chunk has its own Rust statics and memory; library globals are not
  shared across pages.

## SEO

- `SeoMeta` builder, `seo!` macro, `use_seo_meta`, `use_seo_meta_reactive`.
- Client: writes `document.title` and `<meta data-rux-seo="<id>">`, cleans up on
  unmount.
- Server: collects into a thread-local, then the SSR server injects the tags
  into `<head>`.
- `seo!` is reactive on the client and evaluated once on the server.

## IDE support (rust-analyzer)

- `app/.rux/` must stay **inside the `app` crate root**: rust-analyzer only
  loads files under the crate root. A project-root `.rux/` is invisible to it.
- `ide_pages.rs` gives RA a real module context for page files.
- `app` feature `ide` + `.vscode/settings.json` keep that view enabled even if
  RA is configured for `wasm32`.
- If RA still cannot complete inside `seo!`: that is a `macro_rules!` custom
  syntax limit. Use the `SeoMeta::new().` builder or the extension snippet. The
  Rux VS Code extension in `editors/vscode/` provides field completion.

## Commands

```bash
cargo build -p rux-cli

./target/debug/rux prepare       # generate app/.rux/ only (for IDE)
./target/debug/rux dev           # SSR + watch + restart on [dev] port (4173)
./target/debug/rux dev --release # same, release WASM
./target/debug/rux build         # release: SPA + wasm-opt + Tailwind + SSR server
./target/debug/rux ssr           # run SSR server on [ssr] port (4180)
./target/debug/rux serve         # serve existing dist/ (SPA only)

cargo test -p rux-cli
cargo check -p app --target wasm32-unknown-unknown
# after `rux prepare`:
cargo check --manifest-path app/.rux/ssr-server/Cargo.toml
node --test editors/vscode/test/context.test.js
node scripts/e2e.mjs
```

The SSR server is generated, so run `rux prepare` (or any build) before checking
`app/.rux/ssr-server`.

## Verification checklist

Before calling a change done:

1. `cargo test -p rux-cli`
2. `cargo check -p app --target wasm32-unknown-unknown`
3. `./target/debug/rux build` (WASM chunks, Tailwind, SSR server)
4. `node scripts/e2e.mjs` against a running server (shared state survives
   navigation)
5. Curl the SSR server with JS disabled (plain `curl`) and check that page
   content, `<title>` and meta tags are present in the HTML.
6. Check `app/.rux/manifest.json` and `dist/` contain one chunk per page.

## Common failure modes

- **`wasm-bindgen` version mismatch**: the installed CLI must match the
  `wasm-bindgen` crate version. Codegen pins generated page crates to the
  installed CLI version.
- **RA unresolved module**: generated files must be under `app/`, not the
  project root.
- **`on_cleanup` requires `Send + Sync`**: store non-Send page state in a
  thread-local registry and capture only a numeric id in the cleanup closure.
- **Feature unification**: never enable both `csr` and `ssr` for the same
  build. The SSR server builds `app` with `--no-default-features`-style
  features; the browser build uses `csr`.
- **`include!` paths**: relative to the file that contains the macro, not the
  crate root.
- **`mount_to` returns a guard**: call `.forget()` for the root app or it will
  unmount immediately.
- **Tailwind**: needs `node_modules` (`bun install`) and an
  `app/tailwind.css`; Rux injects the stylesheet link into the built HTML.
- **Running cargo commands in parallel**: they share `target/` and will block
  on Cargo's lock.

## Roadmap status

Done: file router, per-page WASM, shared store, client navigation, incremental
codegen, wasm-opt, Tailwind, SEO, `rux.toml`, watch/live reload, SSR (server
rendered HTML), SSR state serialization, content-hashed chunks + hover preload,
default layout, full hydration of the SSR tree, `rux init`.

Open: finer-grained islands (beyond one island per page).
