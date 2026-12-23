use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, Context, Result};
use serde_json::json;
use walkdir::WalkDir;

#[derive(Clone, Debug, PartialEq, Eq)]
enum RouteSegment {
    Static(String),
    Param(String),
    CatchAll(String),
}

#[derive(Clone, Debug)]
pub struct Page {
    pub id: String,
    pub pattern: String,
    pub source: PathBuf,
    pub chunk: String,
    route: Vec<RouteSegment>,
}

#[derive(Debug)]
pub struct Plan {
    pub root: PathBuf,
    pub app_dir: PathBuf,
    pub gen_dir: PathBuf,
    pub dist: PathBuf,
    pub pages: Vec<Page>,
    pub islands: bool,
}

/// Scan the app's pages directory, generate page crates and the shell's route
/// table.
pub fn generate(root: &Path, app_dir: &Path, islands: bool) -> Result<Plan> {
    let app_dir = app_dir.to_path_buf();
    // Nuxt-style: pages may live at app/pages or app/src/pages.
    let pages_dir = if app_dir.join("src/pages").is_dir() {
        app_dir.join("src/pages")
    } else {
        app_dir.join("pages")
    };
    let gen_dir = app_dir.join(".rux");
    let dist = root.join("dist");

    if !pages_dir.is_dir() {
        bail!("{} does not exist", pages_dir.display());
    }

    let mut pages = discover(&pages_dir)?;
    pages.sort_by(|a, b| {
        let specificity = |page: &Page| -> Vec<u8> {
            page.route
                .iter()
                .map(|segment| match segment {
                    RouteSegment::Static(_) => 0u8,
                    RouteSegment::Param(_) => 1u8,
                    RouteSegment::CatchAll(_) => 2u8,
                })
                .collect()
        };
        specificity(a)
            .cmp(&specificity(b))
            .then_with(|| b.route.len().cmp(&a.route.len()))
            .then_with(|| a.pattern.cmp(&b.pattern))
    });

    let plan = Plan {
        root: root.to_path_buf(),
        app_dir,
        gen_dir,
        dist,
        pages,
        islands,
    };

    write_auto_imports(&plan)?;
    write_page_crates(&plan)?;
    write_routes(&plan)?;
    write_ide_pages(&plan)?;
    write_layouts(&plan)?;
    write_ssr_pages(&plan)?;
    write_hydrate(&plan)?;
    write_ssr_server(&plan)?;
    write_manifest(&plan)?;

    println!(
        "rux: {} page(s) discovered: {}",
        plan.pages.len(),
        plan.pages
            .iter()
            .map(|page| page.pattern.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );

    Ok(plan)
}

fn discover(pages_dir: &Path) -> Result<Vec<Page>> {
    let mut used_ids = HashSet::new();
    let mut pages = Vec::new();

    for entry in WalkDir::new(pages_dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
    {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }

        let relative = path.strip_prefix(pages_dir)?;
        let segments: Vec<String> = relative
            .iter()
            .map(|part| part.to_string_lossy().into_owned())
            .collect();

        let Some(route) = route_segments(segments) else {
            continue;
        };

        let pattern = pattern_for(&route);
        let base_id = base_id_for(&route);
        let id = unique_id(base_id, &mut used_ids);

        pages.push(Page {
            chunk: format!("/pkg/pages/{id}/{id}.js"),
            id,
            pattern,
            source: path.to_path_buf(),
            route,
        });
    }

    Ok(pages)
}

/// Convert filesystem segments (last one is `file.rs`) into route segments.
///
/// Returns `None` for private files/directories such as `_components` or
/// `.hidden.rs`.
fn route_segments(mut segments: Vec<String>) -> Option<Vec<RouteSegment>> {
    let last = segments.pop()?;
    let stem = last.trim_end_matches(".rs").to_string();
    segments.push(stem);

    // `_components`, `_layout.rs`, `.hidden` etc. are not routes.
    if segments
        .iter()
        .any(|segment| segment.starts_with('_') || segment.starts_with('.'))
    {
        return None;
    }

    let mut route = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let is_last = index + 1 == segments.len();
        if is_last && segment == "index" {
            continue;
        }
        if segment.starts_with('(') && segment.ends_with(')') {
            continue; // route group
        }
        if segment.starts_with('[') && segment.ends_with(']') {
            let inner = &segment[1..segment.len() - 1];
            if let Some(rest) = inner.strip_prefix("...") {
                route.push(RouteSegment::CatchAll(rest.to_string()));
            } else {
                route.push(RouteSegment::Param(inner.to_string()));
            }
        } else {
            route.push(RouteSegment::Static(segment.clone()));
        }
    }

    Some(route)
}

fn pattern_for(route: &[RouteSegment]) -> String {
    if route.is_empty() {
        return "/".to_string();
    }
    format!(
        "/{}",
        route
            .iter()
            .map(|segment| match segment {
                RouteSegment::Static(value) => value.clone(),
                RouteSegment::Param(name) => format!(":{name}"),
                RouteSegment::CatchAll(name) => format!("*{name}"),
            })
            .collect::<Vec<_>>()
            .join("/")
    )
}

fn base_id_for(route: &[RouteSegment]) -> String {
    let parts: Vec<String> = route
        .iter()
        .map(|segment| match segment {
            RouteSegment::Static(value) => value.clone(),
            RouteSegment::Param(name) | RouteSegment::CatchAll(name) => name.clone(),
        })
        .collect();
    let joined = parts.join("_");
    sanitize(if joined.is_empty() { "index" } else { &joined })
}

fn unique_id(base: String, used: &mut HashSet<String>) -> String {
    let mut id = base.clone();
    let mut suffix = 2;
    while !used.insert(id.clone()) {
        id = format!("{base}_{suffix}");
        suffix += 1;
    }
    id
}

fn sanitize(value: &str) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// Generates the auto-import prelude for `components/`, `composables/` and
/// `utils/`.
///
/// Rust has no import-injection step like Nuxt's unimport. Instead every page
/// gets a generated module that includes the files and glob re-exports their
/// public items, so names are in scope without a manual `use`.
fn write_auto_imports(plan: &Plan) -> Result<()> {
    let mut output = String::new();
    output.push_str("// @generated by rux. Do not edit by hand.\n");
    output.push_str("#[allow(unused_imports)]\nuse super::*;\n\n");

    let mut used = HashSet::new();
    for (name, directory) in [
        ("components", plan.app_dir.join("src/components")),
        ("composables", plan.app_dir.join("src/composables")),
        ("utils", plan.app_dir.join("src/utils")),
    ] {
        output.push_str(&format!(
            "#[allow(unused_imports)]\npub mod {name} {{\n    #[allow(unused_imports)]\n    use super::*;\n"
        ));

        let mut files = Vec::new();
        if directory.is_dir() {
            for entry in WalkDir::new(&directory)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_file())
            {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                    continue;
                }
                let relative = path.strip_prefix(&directory)?;
                if relative.iter().any(|part| {
                    let part = part.to_string_lossy();
                    part.starts_with('_') || part.starts_with('.')
                }) {
                    continue;
                }
                files.push(path.to_path_buf());
            }
        }
        files.sort();

        let mut modules = Vec::new();
        for file in files {
            let relative = file.strip_prefix(&directory)?;
            let base = sanitize(
                &relative
                    .with_extension("")
                    .to_string_lossy()
                    .replace('/', "_"),
            );
            let module = unique_id(base, &mut used);
            let source = format!("{:?}", file);
            output.push_str(&format!(
                "    #[allow(unused_imports)]\n    pub mod {module} {{\n        #[allow(unused_imports)]\n        use super::*;\n        include!({source});\n    }}\n"
            ));
            modules.push(module);
        }
        for module in modules {
            output.push_str(&format!(
                "    #[allow(unused_imports)]\n    pub use {module}::*;\n"
            ));
        }

        output.push_str("}\n");
        output.push_str(&format!(
            "#[allow(unused_imports)]\npub use {name}::*;\n\n"
        ));
    }

    write_if_changed(&plan.gen_dir.join("auto_imports.rs"), &output)
}

fn write_page_crates(plan: &Plan) -> Result<()> {
    let pages_dir = plan.gen_dir.join("pages");
    fs::create_dir_all(&pages_dir)?;

    let rux_core = framework_crate(plan, "rux-core");
    let wasm_bindgen_version = wasm_bindgen_version();

    let mut expected = HashSet::new();
    let auto_imports = format!("{:?}", plan.gen_dir.join("auto_imports.rs"));
    for page in &plan.pages {
        expected.insert(page.id.clone());

        let crate_dir = pages_dir.join(&page.id);
        fs::create_dir_all(crate_dir.join("src"))?;

        write_if_changed(
            &crate_dir.join("Cargo.toml"),
            &page_manifest(page, &rux_core, &wasm_bindgen_version),
        )?;
        write_if_changed(&crate_dir.join("src/lib.rs"), &page_lib(page, &auto_imports))?;
    }

    // Drop entry crates for pages that no longer exist.
    for entry in fs::read_dir(&pages_dir)? {
        let entry = entry?;
        let stale = entry.file_type()?.is_dir()
            && !expected.contains(&entry.file_name().to_string_lossy().into_owned());
        if stale {
            fs::remove_dir_all(entry.path())?;
        }
    }

    Ok(())
}

/// Write only when the content changed, so Cargo does not rebuild unchanged
/// pages.
fn write_if_changed(path: &Path, contents: &str) -> Result<()> {
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == contents {
            return Ok(());
        }
    }
    fs::write(path, contents).with_context(|| format!("writing {}", path.display()))
}

fn page_manifest(page: &Page, rux_core: &str, wasm_bindgen_version: &str) -> String {
    format!(
        r#"[package]
name = "rux-page-{id}"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[lib]
crate-type = ["cdylib"]

[dependencies]
leptos = {{ version = "0.8", features = ["csr"] }}
rux-core = {{ {rux_core}, features = ["csr"] }}
wasm-bindgen = "={wasm_bindgen_version}"
wasm-bindgen-futures = "0.4"
js-sys = "0.3"
web-sys = {{ version = "0.3", features = [
    "Document",
    "Element",
    "Event",
    "HtmlElement",
    "HtmlInputElement",
    "Location",
    "MouseEvent",
    "Window",
    "console",
] }}
serde = {{ version = "1", features = ["derive"] }}
serde-wasm-bindgen = "0.6"
serde_json = "1"
console_error_panic_hook = "0.1"

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
"#,
        id = page.id,
    )
}

fn page_lib(page: &Page, auto_imports: &str) -> String {
    // Debug formatting of a PathBuf produces a valid quoted Rust string literal.
    let source = format!("{:?}", page.source);
    format!(
        r#"// @generated by rux from {source}
#![allow(unused_imports, dead_code, clippy::all)]

// Auto-import: every page sees the Leptos prelude plus Rux helpers
// (use_param, use_query, use_shared_state, Link, navigate, ...) and
// user components/composables from app/src.
use rux_core::prelude::*;
use wasm_bindgen::prelude::*;

mod auto_imports {{
    include!({auto_imports});
}}
use auto_imports::*;

mod user_page {{
    #[allow(unused_imports)]
    use super::*;
    include!({source});
}}

#[wasm_bindgen]
pub fn mount(el: web_sys::HtmlElement, ctx: wasm_bindgen::JsValue) {{
    rux_core::mount_page(el, ctx, || view! {{ <user_page::Page/> }});
}}

#[wasm_bindgen]
pub fn unmount() {{
    rux_core::unmount_page();
}}
"#
    )
}

pub fn write_routes(plan: &Plan) -> Result<()> {
    let mut output = String::new();
    output.push_str("// @generated by rux. Do not edit by hand.\n");
    output.push_str("// Included by app/src/main.rs from app/.rux/generated.rs.\n\n");
    output.push_str("use leptos::prelude::*;\n");
    output.push_str(
        "use leptos_router::components::{Outlet, ParentRoute, Route, Routes};\n",
    );
    output.push_str("use leptos_router::path;\n\n");
    output.push_str("use app::Layout;\n");
    output.push_str("use rux_core::PageView;\n\n");
    output.push_str("pub fn app_routes() -> impl IntoView {\n");
    output.push_str("    view! {\n");
    output.push_str(
        "        <Routes fallback=|| view! { <div class=\"not-found\"><h1>\"404\"</h1><p>\"No page matches this route.\"</p><a href=\"/\">\"Back home\"</a></div> }>\n",
    );
    output.push_str(
        "            <ParentRoute path=path!(\"\") view=move || view! { <Layout><Outlet/></Layout> }>\n",
    );
    for page in &plan.pages {
        // Child routes are relative to the layout's parent route.
        let relative = page.pattern.trim_start_matches('/');
        output.push_str(&format!(
            "                <Route path=path!(\"{}\") view=move || view! {{ <PageView chunk=\"{}\"/> }}/>\n",
            relative, page.chunk
        ));
    }
    output.push_str("            </ParentRoute>\n");
    output.push_str("        </Routes>\n");
    output.push_str("    }\n");
    output.push_str("}\n\n");

    // Route table used for preloading chunks on hover.
    output.push_str("pub const ROUTES: &[(&str, &str)] = &[\n");
    for page in &plan.pages {
        output.push_str(&format!(
            "    ({:?}, {:?}),\n",
            page.pattern, page.chunk
        ));
    }
    output.push_str("];\n");

    fs::create_dir_all(&plan.gen_dir)?;
    write_if_changed(&plan.gen_dir.join("generated.rs"), &output)?;
    Ok(())
}

/// Generates a host-only module tree of every page.
///
/// It is compiled only for non-WASM targets (see `app/src/main.rs`), so the
/// real WASM chunks are unaffected. rust-analyzer analyzes the host target and
/// gets name resolution, hover and auto-import inside page files.
fn write_ide_pages(plan: &Plan) -> Result<()> {
    let mut output = String::new();
    output.push_str("// @generated by rux for editor tooling (host target only).\n");
    output.push_str("// Included by app/src/main.rs for rust-analyzer.\n\n");
    output.push_str("use rux_core::prelude::*;\n\n");
    output.push_str(&format!(
        "mod auto_imports {{\n    include!({:?});\n}}\n#[allow(unused_imports)]\nuse auto_imports::*;\n\n",
        plan.gen_dir.join("auto_imports.rs").display().to_string()
    ));

    for page in &plan.pages {
        let source = format!("{:?}", page.source);
        output.push_str(&format!(
            "#[allow(unused_imports)]\npub mod page_{id} {{\n    use super::*;\n    include!({source});\n}}\n\n",
            id = page.id,
        ));
    }

    write_if_changed(&plan.gen_dir.join("ide_pages.rs"), &output)
}

/// Generates the layout module used by both the browser shell and SSR.
fn write_layouts(plan: &Plan) -> Result<()> {
    let layout = plan.app_dir.join("src/layouts/default.rs");
    let mut output = String::new();
    output.push_str("// @generated by rux. Do not edit by hand.\n");
    output.push_str("use leptos::prelude::*;\n\n");
    output.push_str("pub mod default {\n    use super::*;\n");

    if layout.is_file() {
        output.push_str(&format!("    include!({:?});\n", layout.display().to_string()));
    } else {
        output.push_str(
            "    #[component]\n    pub fn Layout(children: Children) -> impl IntoView {\n        children()\n    }\n",
        );
    }

    output.push_str("}\n");
    write_if_changed(&plan.gen_dir.join("layouts.rs"), &output)
}

/// Generates the server-side route matcher and page dispatch table.
fn write_ssr_pages(plan: &Plan) -> Result<()> {
    let mut output = String::new();
    output.push_str("// @generated by rux. Do not edit by hand.\n");
    output.push_str("// Server-side page table used by the `ssr` binary.\n\n");
    output.push_str("use std::collections::HashMap;\n\n");
    output.push_str("use rux_core::prelude::*;\n\n");
    output.push_str(&format!(
        "mod auto_imports {{\n    include!({:?});\n}}\n#[allow(unused_imports)]\nuse auto_imports::*;\n\n",
        plan.gen_dir.join("auto_imports.rs").display().to_string()
    ));

    for page in &plan.pages {
        let source = format!("{:?}", page.source);
        output.push_str(&format!(
            "#[allow(unused_imports)]\npub mod page_{id} {{\n    use super::*;\n    include!({source});\n}}\n\n",
            id = page.id,
        ));
    }

    if plan.islands {
        for page in &plan.pages {
            output.push_str(&format!(
                "#[island]\npub fn IslandPage_{id}() -> impl IntoView {{\n    view! {{ <page_{id}::Page/> }}\n}}\n\n",
                id = page.id,
            ));
        }
    }

    output.push_str(
        "#[derive(Clone, Debug)]\npub struct Matched {\n    pub id: &'static str,\n    pub params: HashMap<String, String>,\n}\n\n",
    );
    output.push_str("pub fn match_route(path: &str) -> Option<Matched> {\n");
    output.push_str("    let path = path.trim_end_matches('/');\n");
    output.push_str(
        "    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();\n",
    );

    for page in &plan.pages {
        let mut conditions = Vec::new();
        let mut captures = Vec::new();
        let catch_all = matches!(page.route.last(), Some(RouteSegment::CatchAll(_)));

        if catch_all {
            conditions.push(format!("parts.len() >= {}", page.route.len()));
        } else {
            conditions.push(format!("parts.len() == {}", page.route.len()));
        }

        for (index, segment) in page.route.iter().enumerate() {
            match segment {
                RouteSegment::Static(value) => {
                    conditions.push(format!("parts[{index}] == {value:?}"));
                }
                RouteSegment::Param(name) => captures.push(format!(
                    "params.insert({name:?}.to_string(), parts[{index}].to_string());"
                )),
                RouteSegment::CatchAll(name) => captures.push(format!(
                    "params.insert({name:?}.to_string(), parts[{index}..].join(\"/\"));"
                )),
            }
        }

        output.push_str(&format!("    if {} {{\n", conditions.join(" && ")));
        if captures.is_empty() {
            output.push_str(
                "        let params: HashMap<String, String> = HashMap::new();\n",
            );
        } else {
            output.push_str(
                "        let mut params: HashMap<String, String> = HashMap::new();\n",
            );
        }
        for capture in captures {
            output.push_str(&format!("        {capture}\n"));
        }
        output.push_str(&format!(
            "        return Some(Matched {{ id: {:?}, params }});\n    }}\n",
            page.id,
        ));
    }

    output.push_str("    None\n}\n\n");
    output.push_str(
        "pub fn render_page(id: &str) -> Option<AnyView> {\n    match id {\n",
    );
    for page in &plan.pages {
        let page_view = if plan.islands {
            format!("view! {{ <IslandPage_{} /> }}", page.id)
        } else {
            format!("view! {{ <page_{}::Page/> }}", page.id)
        };
        output.push_str(&format!(
            "        {:?} => Some({page_view}.into_any()),\n",
            page.id,
        ));
    }
    output.push_str("        _ => None,\n    }\n}\n");

    write_if_changed(&plan.gen_dir.join("ssr_pages.rs"), &output)
}

/// Generates the hydration entry crate under `app/.rux/hydrate`.
fn write_hydrate(plan: &Plan) -> Result<()> {
    let dir = plan.gen_dir.join("hydrate");
    fs::create_dir_all(dir.join("src"))?;

    let rux_core = framework_crate(plan, "rux-core");
    let leptos_features = if plan.islands {
        "\"hydrate\", \"islands\""
    } else {
        "\"hydrate\""
    };
    let manifest = format!(
        r#"[package]
name = "rux-hydrate"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[lib]
crate-type = ["cdylib"]

[dependencies]
app = {{ path = "../..", default-features = false, features = ["hydrate"] }}
rux-core = {{ {rux_core} }}
leptos = {{ version = "0.8", features = [{leptos_features}] }}
wasm-bindgen = "0.2"
js-sys = "0.3"
web-sys = {{ version = "0.3", features = [
    "Document",
    "Element",
    "EventTarget",
    "History",
    "HtmlElement",
    "Location",
    "MouseEvent",
    "PopStateEvent",
    "Window",
    "console",
] }}
console_error_panic_hook = "0.1"
"#
    );

    write_if_changed(&dir.join("Cargo.toml"), &manifest)?;
    write_if_changed(
        &dir.join("src/lib.rs"),
        &include_str!("../templates/hydrate/lib.rs")
            .replace("__RUX_ISLANDS__", if plan.islands { "true" } else { "false" }),
    )
}

/// A path dependency on a framework crate when available, otherwise a version
/// requirement (once the crates are published).
fn framework_crate(plan: &Plan, name: &str) -> String {
    let environment = std::env::var_os("RUX_FRAMEWORK_PATH").map(PathBuf::from);
    let local = environment
        .as_ref()
        .map(|root| root.join("crates").join(name))
        .unwrap_or_else(|| plan.root.join("crates").join(name));
    let embedded = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name);
    let path = if local.join("Cargo.toml").is_file() {
        local
    } else {
        embedded
    };

    if path.join("Cargo.toml").is_file() {
        format!(
            "path = {:?}, default-features = false",
            path.display().to_string()
        )
    } else {
        format!(
            "version = {:?}, default-features = false",
            env!("CARGO_PKG_VERSION")
        )
    }
}

/// Generates the native SSR server crate under `app/.rux/ssr-server`.
fn write_ssr_server(plan: &Plan) -> Result<()> {
    let dir = plan.gen_dir.join("ssr-server");
    fs::create_dir_all(dir.join("src"))?;

    let rux_ssr = framework_crate(plan, "rux-ssr");

    let leptos_features = if plan.islands {
        "\"ssr\", \"islands\""
    } else {
        "\"ssr\""
    };

    let manifest = format!(
        r#"[package]
name = "rux-ssr-server"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[dependencies]
app = {{ path = "../..", default-features = false, features = ["ssr"] }}
rux_core = {{ package = "rux-ssr", {rux_ssr} }}
leptos = {{ version = "0.8", features = [{leptos_features}] }}
serde_json = "1"
futures = "0.3"
any_spawner = {{ version = "0.3", features = ["futures-executor"] }}
"#
    );

    write_if_changed(&dir.join("Cargo.toml"), &manifest)?;
    write_if_changed(
        &dir.join("src/main.rs"),
        &include_str!("../templates/ssr-server/main.rs")
            .replace("__RUX_ISLANDS__", if plan.islands { "true" } else { "false" }),
    )
}

pub fn write_manifest(plan: &Plan) -> Result<()> {
    let pages: Vec<_> = plan
        .pages
        .iter()
        .map(|page| {
            json!({
                "id": page.id,
                "path": page.pattern,
                "source": page.source,
                "chunk": page.chunk,
                "wasm": format!("/pkg/pages/{id}/{id}_bg.wasm", id = page.id),
            })
        })
        .collect();

    let manifest = json!({
        "framework": "rux",
        "pages": pages,
    });

    fs::create_dir_all(&plan.gen_dir)?;
    write_if_changed(
        &plan.gen_dir.join("manifest.json"),
        &serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(())
}

fn wasm_bindgen_version() -> String {
    Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|stdout| {
            stdout
                .split_whitespace()
                .last()
                .map(|version| version.to_string())
        })
        .unwrap_or_else(|| "0.2".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parse a path relative to pages/ into (route pattern, base id).
    fn route(path: &str) -> Option<(String, String)> {
        let segments = path.split('/').map(str::to_string).collect();
        route_segments(segments).map(|route| (pattern_for(&route), base_id_for(&route)))
    }

    #[test]
    fn index_is_root() {
        assert_eq!(route("index.rs").unwrap(), ("/".into(), "index".into()));
    }

    #[test]
    fn nested_and_dynamic_routes() {
        assert_eq!(
            route("blog/[slug].rs").unwrap(),
            ("/blog/:slug".into(), "blog_slug".into())
        );
        assert_eq!(
            route("blog/index.rs").unwrap(),
            ("/blog".into(), "blog".into())
        );
    }

    #[test]
    fn route_groups_are_skipped() {
        assert_eq!(
            route("(admin)/dashboard.rs").unwrap(),
            ("/dashboard".into(), "dashboard".into())
        );
    }

    #[test]
    fn catch_all_routes() {
        let (pattern, id) = route("docs/[...path].rs").unwrap();
        assert_eq!(pattern, "/docs/*path");
        assert_eq!(id, "docs_path");
    }

    #[test]
    fn private_files_are_not_routes() {
        assert!(route("_components/button.rs").is_none());
        assert!(route(".hidden.rs").is_none());
        assert!(route("blog/_helpers.rs").is_none());
    }

    #[test]
    fn ids_are_sanitized_and_deduplicated() {
        assert_eq!(sanitize("Blog Post"), "blog_post");
        let mut used = HashSet::new();
        assert_eq!(unique_id("blog_slug".into(), &mut used), "blog_slug");
        assert_eq!(unique_id("blog_slug".into(), &mut used), "blog_slug_2");
        assert_eq!(unique_id("blog_slug".into(), &mut used), "blog_slug_3");
    }
}
