# rux-ssr

Server-side runtime for [Rux](https://github.com/benza-1156c/rux), a
Nuxt-shaped web framework for Rust built on [Leptos](https://leptos.dev).

It mirrors the subset of `rux-core` that page code uses, but targets native
Leptos SSR instead of the browser. The generated SSR server depends on this
crate under the name `rux_core`, so the same page files compile on both sides.

## What it provides

- JSON-backed shared store (`Store`, `StoreRoot`, `use_shared_state`)
- page context (`PageMeta`, `use_param`, `use_query`, `navigate`)
- plain-anchor `Link`
- SEO collector (`SeoMeta`, `use_seo_meta`, `seo!`) injected into the HTML head

## Install

```bash
cargo add rux-ssr
```

This is normally pulled in by the SSR server that `rux` generates. See
[`rux-cli`](https://crates.io/crates/rux-cli) and
[`rux-core`](https://crates.io/crates/rux-core).

## Documentation

- [Architecture](https://github.com/benza-1156c/rux/blob/main/docs/ARCHITECTURE.md)
- [Main README](https://github.com/benza-1156c/rux)

Licensed under MIT.
