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
}

/// Scan the app's pages directory, generate page crates and the shell's route
/// table.
pub fn generate(root: &Path, app_dir: &Path) -> Result<Plan> {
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
    };

    write_page_crates(&plan)?;
    write_routes(&plan)?;
    write_ide_pages(&plan)?;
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

fn write_page_crates(plan: &Plan) -> Result<()> {
    let pages_dir = plan.gen_dir.join("pages");
    fs::create_dir_all(&pages_dir)?;

    let rux_core = plan.root.join("crates/rux-core");
    let wasm_bindgen_version = wasm_bindgen_version();

    let mut expected = HashSet::new();
    for page in &plan.pages {
        expected.insert(page.id.clone());

        let crate_dir = pages_dir.join(&page.id);
        fs::create_dir_all(crate_dir.join("src"))?;

        write_if_changed(
            &crate_dir.join("Cargo.toml"),
            &page_manifest(page, &rux_core, &wasm_bindgen_version),
        )?;
        write_if_changed(&crate_dir.join("src/lib.rs"), &page_lib(page))?;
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

fn page_manifest(page: &Page, rux_core: &Path, wasm_bindgen_version: &str) -> String {
    let rux_core = rux_core.display().to_string().replace('\\', "\\\\");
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
rux-core = {{ path = "{rux_core}" }}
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

fn page_lib(page: &Page) -> String {
    // Debug formatting of a PathBuf produces a valid quoted Rust string literal.
    let source = format!("{:?}", page.source);
    format!(
        r#"// @generated by rux from {source}
#![allow(unused_imports, dead_code, clippy::all)]

// Auto-import: every page sees the Leptos prelude plus Rux helpers
// (use_param, use_query, use_shared_state, Link, navigate, ...).
use rux_core::prelude::*;
use wasm_bindgen::prelude::*;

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

fn write_routes(plan: &Plan) -> Result<()> {
    let mut output = String::new();
    output.push_str("// @generated by rux. Do not edit by hand.\n");
    output.push_str("// Included from .rux/generated.rs via app/build.rs.\n\n");
    output.push_str("use leptos::prelude::*;\n");
    output.push_str("use leptos_router::components::{Route, Routes};\n");
    output.push_str("use leptos_router::path;\n\n");
    output.push_str("use rux_core::PageView;\n\n");
    output.push_str("pub fn app_routes() -> impl IntoView {\n");
    output.push_str("    view! {\n");
    output.push_str(
        "        <Routes fallback=|| view! { <div class=\"not-found\"><h1>\"404\"</h1><p>\"No page matches this route.\"</p><a href=\"/\">\"Back home\"</a></div> }>\n",
    );
    for page in &plan.pages {
        output.push_str(&format!(
            "            <Route path=path!(\"{}\") view=move || view! {{ <PageView chunk=\"{}\"/> }}/>\n",
            page.pattern, page.chunk
        ));
    }
    output.push_str("        </Routes>\n");
    output.push_str("    }\n");
    output.push_str("}\n");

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
    output.push_str("// Included from .rux/ide_pages.rs via app/build.rs.\n\n");
    output.push_str("use rux_core::prelude::*;\n\n");

    for page in &plan.pages {
        let source = format!("{:?}", page.source);
        output.push_str(&format!(
            "#[allow(unused_imports)]\npub mod page_{id} {{\n    use super::*;\n    include!({source});\n}}\n\n",
            id = page.id,
        ));
    }

    write_if_changed(&plan.gen_dir.join("ide_pages.rs"), &output)
}

fn write_manifest(plan: &Plan) -> Result<()> {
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
