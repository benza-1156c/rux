# rux-core

Browser runtime for [Rux](https://github.com/benza-1156c/rux), a
Nuxt-shaped web framework for Rust built on [Leptos](https://leptos.dev).

This crate is what a Rux page chunk links against:

- shared reactive store (`Store`, `StoreRoot`, `use_shared_state`)
- page ABI (`mount_page`, `unmount_page`)
- page context (`PageMeta`, `use_param`, `use_query`, `navigate`, `Link`)
- SEO helpers (`SeoMeta`, `use_seo_meta`, `seo!`)
- `PageView`, the host-side chunk loader, behind the `host` feature

## Install

```bash
cargo add rux-core
```

Most apps use it through the generated page entry points rather than directly.
For server-side rendering see [`rux-ssr`](https://crates.io/crates/rux-ssr), and
for the CLI see [`rux-cli`](https://crates.io/crates/rux-cli).

## Features

| Feature | Purpose |
| --- | --- |
| `csr` | Browser rendering |
| `hydrate` | Hydration entry builds |
| `host` | Router integration and `PageView` (shell only) |

## Documentation

- [Architecture](https://github.com/benza-1156c/rux/blob/main/docs/ARCHITECTURE.md)
- [Main README](https://github.com/benza-1156c/rux)

Licensed under MIT.
