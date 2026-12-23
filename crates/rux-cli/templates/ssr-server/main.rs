//! Server-side rendering for the Rux demo.
//!
//! It renders the matched page with Leptos SSR, injects the HTML into the SPA
//! template, and serves the existing per-page WASM chunks. The browser chunks
//! then take over interactivity.

use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
};

use app::{Chrome, Layout};
use futures::{Stream, StreamExt};
use leptos::prelude::*;
use rux_core::{reset_seo, take_seo, use_shared_state, PageMeta, StoreRoot};

#[allow(unused_imports)]
mod pages {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../ssr_pages.rs"
    ));
}
use pages::{match_route, render_page};

const ISLANDS: bool = __RUX_ISLANDS__;

fn main() {
    any_spawner::Executor::init_futures_executor().ok();

    let port: u16 = std::env::var("RUX_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3000);
    let dist = PathBuf::from(std::env::var("RUX_DIST").unwrap_or_else(|_| "dist".to_string()));
    let dist = dist.canonicalize().unwrap_or(dist);

    let listener = TcpListener::bind(("127.0.0.1", port))
        .unwrap_or_else(|error| panic!("failed to bind 127.0.0.1:{port}: {error}"));

    println!(
        "rux ssr: serving {} at http://127.0.0.1:{port}",
        dist.display()
    );

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let dist = dist.clone();
        thread::spawn(move || {
            if let Err(error) = handle(stream, &dist) {
                eprintln!("rux ssr: request failed: {error}");
            }
        });
    }
}

fn handle(mut stream: TcpStream, dist: &Path) -> std::io::Result<()> {
    let mut buffer = [0u8; 8192];
    let read = stream.read(&mut buffer)?;
    if read == 0 {
        return Ok(());
    }

    let request = String::from_utf8_lossy(&buffer[..read]);
    let accepts_gzip = request.lines().any(|line| {
        let line = line.to_ascii_lowercase();
        line.starts_with("accept-encoding:") && line.contains("gzip")
    });
    let first_line = request.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let target = parts.next().unwrap_or("/");
    let head_only = method == "HEAD";

    if method != "GET" && !head_only {
        return respond(
            &mut stream,
            405,
            "text/plain",
            b"method not allowed",
            head_only,
            None,
            "no-store",
        );
    }

    let (path, query) = split_target(target);

    if path == "/__rux_dev" {
        let body = fs::read(dist.join(".rux-dev.json"))
            .unwrap_or_else(|_| b"{\"building\":false,\"version\":0}".to_vec());
        return respond(
            &mut stream,
            200,
            "application/json",
            &body,
            head_only,
            None,
            "no-store",
        );
    }

    let is_asset = path.starts_with("/pkg/")
        || path == "/styles.css"
        || Path::new(&path).extension().is_some();

    if is_asset {
        if let Some(file) = resolve(dist, &path) {
            let content_type = content_type(&file);
            let hashed = path.starts_with("/pkg/pages/")
                && path
                    .split('/')
                    .nth(3)
                    .is_some_and(|directory| directory.contains('-'));
            let cache_control = if hashed {
                "public, max-age=31536000, immutable"
            } else {
                "no-store"
            };
            let (file, content_encoding) = if accepts_gzip
                && !content_type.starts_with("text/html")
            {
                let compressed = PathBuf::from(format!("{}.gz", file.display()));
                if compressed.is_file() {
                    (compressed, Some("gzip"))
                } else {
                    (file, None)
                }
            } else {
                (file, None)
            };
            let body = fs::read(&file)?;
            return respond(
                &mut stream,
                200,
                content_type,
                &body,
                head_only,
                content_encoding,
                cache_control,
            );
        }
        return respond(
            &mut stream,
            404,
            "text/plain",
            b"not found",
            head_only,
            None,
            "no-store",
        );
    }

    // GET routes are streamed; HEAD and 404 use the buffered path.
    if !head_only && render_streaming(&path, &query, dist, &mut stream)? {
        return Ok(());
    }

    let (status, html) = render(&path, &query, dist);
    respond(
        &mut stream,
        status,
        "text/html; charset=utf-8",
        html.as_bytes(),
        head_only,
        None,
        "no-store",
    )
}

fn render(path: &str, query: &HashMap<String, String>, dist: &Path) -> (u16, String) {
    let template = fs::read_to_string(dist.join("index.html"))
        .unwrap_or_else(|_| FALLBACK_TEMPLATE.to_string());
    let hydrate = dist.join("pkg/hydrate/hydrate.js").is_file();
    let dev_version = std::env::var("RUX_DEV")
        .ok()
        .map(|_| read_dev_version(dist));

    let Some(matched) = match_route(path) else {
        return (
            404,
            inject(&template, &render_not_found(path), "", "{}", hydrate, dev_version),
        );
    };

    reset_seo();

    let store_root = StoreRoot::new();
    let store = store_root.handle();
    let state = store.clone();

    // Demo: let ?start=5 seed shared state on the server. The snapshot below
    // is serialized to the client, so the browser starts from the same value.
    if let Some(start) = query.get("start").and_then(|value| value.parse::<u32>().ok()) {
        store.set("counter", &start);
    }

    let meta = PageMeta::new(path.to_string(), matched.params.clone(), query.clone());

    let owner = Owner::new();
    let body = owner.with(|| {
        provide_context(store);
        provide_context(meta);

        let counter = use_shared_state::<u32>("counter", || 0);
        let badge = view! {
            <span class="badge">"counter = " {counter.get().to_string()}</span>
        }
        .into_any();

        let page = render_page(matched.id)
            .unwrap_or_else(|| view! { <p>"Page not found."</p> }.into_any());

        view! { <Chrome badge=badge><Layout>{page}</Layout></Chrome> }
            .to_html_stream_in_order()
            .fold(String::new(), |mut html, chunk| {
                html.push_str(&chunk);
                async move { html }
            })
    });
    let body = futures::executor::block_on(body);

    let head: String = take_seo()
        .iter()
        .map(|meta| meta.head_html())
        .collect();
    let state = serde_json::to_string(&serde_json::Value::Object(state.snapshot()))
        .unwrap_or_else(|_| "{}".to_string());

    (200, inject(&template, &body, &head, &state, hydrate, dev_version))
}

fn render_not_found(path: &str) -> String {
    let message = format!("No page matches {path}.");
    let owner = Owner::new();
    owner.with(|| {
        view! {
            <Chrome>
                <Layout>
                    <section class="not-found">
                        <p class="kicker">"404"</p>
                        <h1>"This route has no page."</h1>
                        <p>{message}</p>
                        <a href="/">"Back home"</a>
                    </section>
                </Layout>
            </Chrome>
        }
        .to_html()
    })
}

fn prepare_template(
    template: &str,
    head: &str,
    state: &str,
    hydrate: bool,
    dev_version: Option<u64>,
) -> String {
    let mut html = template.to_string();

    if !head.is_empty() {
        // Replace the template's default title with the page's head.
        if let Some(start) = html.find("<title>") {
            if let Some(end) = html[start..].find("</title>") {
                html.replace_range(start..start + end + "</title>".len(), "");
            }
        }
        html = html.replacen("</head>", &format!("{head}</head>"), 1);
    }

    // Make the SSR store available before the client WASM starts.
    html = html.replacen(
        "<script type=\"module\">",
        &format!(
            "<script>window.__RUX_STATE__ = {state};</script>\n    <script type=\"module\">"
        ),
        1,
    );

    if hydrate {
        if let Some(start) = html.find("<script type=\"module\">") {
            if let Some(end) = html[start..].find("</script>") {
                let end = start + end + "</script>".len();
                let script = if ISLANDS {
                    ISLAND_SCRIPT
                } else {
                    HYDRATE_SCRIPT
                };
                html.replace_range(start..end, script);
            }
        }
    }

    if let Some(version) = dev_version {
        let script = DEV_SCRIPT.replace("__VERSION__", &version.to_string());
        html = html.replacen("</body>", &format!("{script}</body>"), 1);
    }

    html
}

fn inject(
    template: &str,
    body: &str,
    head: &str,
    state: &str,
    hydrate: bool,
    dev_version: Option<u64>,
) -> String {
    let prepared = prepare_template(template, head, state, hydrate, dev_version);
    prepared.replacen(
        "<div id=\"app\"></div>",
        &format!("<div id=\"app\">{body}</div>"),
        1,
    )
}

fn split_app(template: &str) -> (String, String) {
    const MARKER: &str = "<div id=\"app\"></div>";
    match template.split_once(MARKER) {
        Some((before, after)) => (
            format!("{before}<div id=\"app\">"),
            format!("</div>{after}"),
        ),
        None => (template.to_string(), String::new()),
    }
}

/// Streams the matched route into `http` with chunked transfer encoding.
/// Returns false when no route matches (caller falls back to the buffered 404).
fn render_streaming(
    path: &str,
    query: &HashMap<String, String>,
    dist: &Path,
    http: &mut TcpStream,
) -> std::io::Result<bool> {
    let Some(matched) = match_route(path) else {
        return Ok(false);
    };

    let template = fs::read_to_string(dist.join("index.html"))
        .unwrap_or_else(|_| FALLBACK_TEMPLATE.to_string());
    let hydrate = dist.join("pkg/hydrate/hydrate.js").is_file();
    let dev_version = std::env::var("RUX_DEV")
        .ok()
        .map(|_| read_dev_version(dist));

    reset_seo();
    let store_root = StoreRoot::new();
    let store = store_root.handle();
    let state = store.clone();
    if let Some(start) = query
        .get("start")
        .and_then(|value| value.parse::<u32>().ok())
    {
        store.set("counter", &start);
    }
    let meta = PageMeta::new(path.to_string(), matched.params.clone(), query.clone());

    let owner = Owner::new();
    owner.with(|| -> std::io::Result<()> {
        provide_context(store);
        provide_context(meta);

        let counter = use_shared_state::<u32>("counter", || 0);
        let badge = view! {
            <span class="badge">"counter = " {counter.get_untracked().to_string()}</span>
        }
        .into_any();
        let page = render_page(matched.id)
            .unwrap_or_else(|| view! { <p>"Page not found."</p> }.into_any());
        let view = view! { <Chrome badge=badge><Layout>{page}</Layout></Chrome> };

        let mut html_stream = Box::pin(view.to_html_stream_in_order());
        let mut buffer = String::new();

        loop {
            let poll = futures::executor::block_on(std::future::poll_fn(|cx| {
                std::task::Poll::Ready(html_stream.as_mut().poll_next(cx))
            }));

            match poll {
                std::task::Poll::Ready(Some(chunk)) => buffer.push_str(&chunk),
                std::task::Poll::Ready(None) => {
                    let head: String =
                        take_seo().iter().map(|meta| meta.head_html()).collect();
                    let state = serde_json::to_string(&serde_json::Value::Object(
                        state.snapshot(),
                    ))
                    .unwrap_or_else(|_| "{}".to_string());
                    let prepared = prepare_template(
                        &template,
                        &head,
                        &state,
                        hydrate,
                        dev_version,
                    );
                    let (prefix, suffix) = split_app(&prepared);

                    begin_chunked(http)?;
                    write_chunk(http, &prefix)?;
                    write_chunk(http, &buffer)?;
                    write_chunk(http, &suffix)?;
                    finish_chunked(http)?;
                    return Ok(());
                }
                std::task::Poll::Pending => {
                    let head: String =
                        take_seo().iter().map(|meta| meta.head_html()).collect();
                    let state = serde_json::to_string(&serde_json::Value::Object(
                        state.snapshot(),
                    ))
                    .unwrap_or_else(|_| "{}".to_string());
                    let prepared = prepare_template(
                        &template,
                        &head,
                        &state,
                        hydrate,
                        dev_version,
                    );
                    let (prefix, suffix) = split_app(&prepared);

                    begin_chunked(http)?;
                    write_chunk(http, &prefix)?;
                    write_chunk(http, &buffer)?;

                    while let Some(chunk) = futures::executor::block_on(html_stream.next()) {
                        write_chunk(http, &chunk)?;
                    }
                    write_chunk(http, &suffix)?;
                    finish_chunked(http)?;
                    return Ok(());
                }
            }
        }
    })?;

    Ok(true)
}

fn begin_chunked(http: &mut TcpStream) -> std::io::Result<()> {
    http.write_all(
        b"HTTP/1.1 200 OK\r\n\
          Content-Type: text/html; charset=utf-8\r\n\
          Transfer-Encoding: chunked\r\n\
          Cache-Control: no-store\r\n\
          Connection: close\r\n\r\n",
    )
}

fn write_chunk(http: &mut TcpStream, data: &str) -> std::io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    write!(http, "{:X}\r\n", data.len())?;
    http.write_all(data.as_bytes())?;
    http.write_all(b"\r\n")
}

fn finish_chunked(http: &mut TcpStream) -> std::io::Result<()> {
    http.write_all(b"0\r\n\r\n")
}

const HYDRATE_SCRIPT: &str = r#"<script type="module">
    import init, { hydrate } from "/pkg/hydrate/hydrate.js";
    init().then(hydrate).catch((error) => console.error(error));
  </script>"#;

const ISLAND_SCRIPT: &str = r#"<script type="module">
    import init, * as mod from "/pkg/hydrate/hydrate.js";
    await init();
    mod.hydrate();
    async function traverse(node) {
      if (node.nodeType !== Node.ELEMENT_NODE) return;
      if (node.tagName.toLowerCase() === "leptos-island") {
        const id = node.dataset.component;
        const island = mod[id];
        if (island) await island(node);
        else console.warn("No WASM function for island", id);
      }
      for (const child of node.children) await traverse(child);
    }
    await traverse(document.body);
  </script>"#;

fn split_target(target: &str) -> (String, HashMap<String, String>) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = percent_decode(path);

    let mut params = HashMap::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        params.insert(percent_decode(key), percent_decode(value));
    }

    (path, params)
}

fn resolve(dist: &Path, path: &str) -> Option<PathBuf> {
    let relative = path.trim_start_matches('/');
    if relative.is_empty() {
        return None;
    }

    let candidate = dist.join(relative);
    let canonical = candidate.canonicalize().ok()?;
    if canonical.starts_with(dist) && canonical.is_file() {
        Some(canonical)
    } else {
        None
    }
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    head_only: bool,
    content_encoding: Option<&str>,
    cache_control: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };

    let encoding = content_encoding
        .map(|encoding| format!("Content-Encoding: {encoding}\r\n"))
        .unwrap_or_default();

    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         {encoding}\
         Content-Length: {}\r\n\
         Cache-Control: {cache_control}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );

    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const DEV_SCRIPT: &str = r#"<script>
(() => {
  const initial = __VERSION__;
  let banner = null;
  setInterval(async () => {
    try {
      const status = await (await fetch("/__rux_dev", { cache: "no-store" })).json();
      if (!banner && status.building) {
        banner = document.createElement("div");
        banner.textContent = "Building...";
        banner.style.cssText = "position:fixed;right:16px;bottom:16px;z-index:99999;padding:10px 14px;border-radius:8px;background:#111;color:#fff;font:13px monospace";
        document.body.appendChild(banner);
      } else if (banner && !status.building) {
        banner.remove();
        banner = null;
      }
      if (!status.building && status.version !== initial) location.reload();
    } catch (_) {}
  }, 300);
})();
</script>"#;

fn read_dev_version(dist: &Path) -> u64 {
    fs::read_to_string(dist.join(".rux-dev.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("version").and_then(|version| version.as_u64()))
        .unwrap_or(0)
}

const FALLBACK_TEMPLATE: &str = r#"<!doctype html>
<html lang="en">
  <head><meta charset="utf-8" /><title>Rux</title></head>
  <body>
    <div id="app"></div>
    <script type="module">
      import init from "/pkg/app/app.js";
      init();
    </script>
  </body>
</html>"#;
