[package]
name = "app"
version.workspace = true
edition.workspace = true
license.workspace = true
publish = false

[features]
default = ["csr"]
# Browser shell (per-page WASM chunks).
csr = [
    "leptos/csr",
    "dep:leptos_router",
    "dep:rux-core",
    "rux-core/csr",
    "rux-core/host",
    "dep:wasm-bindgen",
    "dep:wasm-bindgen-futures",
    "dep:js-sys",
    "dep:web-sys",
    "dep:console_error_panic_hook",
]
# Full hydration of the SSR tree.
hydrate = ["leptos/hydrate"]
# Native server rendering (used by the `ssr` crate).
ssr = ["leptos/ssr"]
# Host-only page view for editors. Never enabled by `rux build`.
ide = []

[dependencies]
leptos = { version = "0.8", default-features = false }
leptos_router = { version = "0.8", optional = true }
rux-core = { __RUX_CORE__ }
wasm-bindgen = { version = "0.2", optional = true }
wasm-bindgen-futures = { version = "0.4", optional = true }
js-sys = { version = "0.3", optional = true }
web-sys = { version = "0.3", optional = true, features = [
    "Document",
    "Element",
    "Event",
    "HtmlElement",
    "Location",
    "MouseEvent",
    "Window",
    "console",
] }
console_error_panic_hook = { version = "0.1", optional = true }
