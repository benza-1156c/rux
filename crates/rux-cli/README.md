# rux-cli

The `rux` command line tool for [Rux](https://github.com/benza-1156c/rux), a
Nuxt-shaped web framework for Rust built on [Leptos](https://leptos.dev).

It provides the file router codegen, per-page WASM chunk builder, Tailwind
pipeline, dev server with live reload, and the SSR server build.

## Install

```bash
cargo install rux-cli
```

## Usage

```bash
rux init my-app      # scaffold a project
cd my-app
rux prepare          # generate app/.rux/ (for rust-analyzer)
rux dev              # SSR + watch + restart
rux build            # production build (chunks, wasm-opt, Tailwind, SSR)
rux ssr              # run the SSR server only
rux serve            # serve an existing dist/ (SPA)
```

Configuration lives in `app/rux.toml` (or a root `rux.toml`):

```toml
[dev]
port = 4173

[ssr]
enabled = true

[build]
debug = false
```

Pages live in `app/src/pages/` and are plain Leptos components:

```rust
#[component]
pub fn Page() -> impl IntoView {
    view! { <h1>"Hello"</h1> }
}
```

## Documentation

- [Architecture](https://github.com/benza-1156c/rux/blob/main/docs/ARCHITECTURE.md)
- [Main README](https://github.com/benza-1156c/rux)

Licensed under MIT.
