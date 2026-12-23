use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    thread,
};

use anyhow::{Context, Result};

/// Minimal static server with SPA fallback for the Rux dev loop.
pub fn serve(dist: &Path, port: u16) -> Result<()> {
    serve_inner(dist, port, None)
}

/// Static server plus live reload for `rux dev`.
pub fn serve_dev(dist: &Path, port: u16, version: Arc<AtomicU64>) -> Result<()> {
    serve_inner(dist, port, Some(version))
}

fn serve_inner(dist: &Path, port: u16, dev: Option<Arc<AtomicU64>>) -> Result<()> {
    let dist = dist
        .canonicalize()
        .with_context(|| format!("{} does not exist - run `rux build` first", dist.display()))?;

    let listener = TcpListener::bind(("127.0.0.1", port))
        .with_context(|| format!("failed to bind 127.0.0.1:{port}"))?;

    println!(
        "rux: serving {} at http://127.0.0.1:{port}{}",
        dist.display(),
        if dev.is_some() { " (dev, live reload)" } else { "" }
    );

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let dist = dist.clone();
        let dev = dev.clone();
        thread::spawn(move || {
            if let Err(error) = handle(stream, &dist, dev.as_ref()) {
                eprintln!("rux: request failed: {error}");
            }
        });
    }

    Ok(())
}

fn handle(
    mut stream: TcpStream,
    dist: &Path,
    dev: Option<&Arc<AtomicU64>>,
) -> Result<()> {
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
    let Some(first_line) = request.lines().next() else {
        return Ok(());
    };
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");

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

    let path = path.split(['?', '#']).next().unwrap_or("/");
    let path = percent_decode(path);

    // Live-reload version endpoint.
    if dev.is_some() && path == "/__rux_version" {
        let body = dev
            .map(|version| version.load(Ordering::SeqCst))
            .unwrap_or(0)
            .to_string();
        return respond(
            &mut stream,
            200,
            "text/plain; charset=utf-8",
            body.as_bytes(),
            head_only,
            None,
            "no-store",
        );
    }

    let mut file = resolve(dist, &path);
    if file.is_none() && Path::new(&path).extension().is_none() {
        // SPA fallback: /blog/intro -> index.html
        file = Some(dist.join("index.html"));
    }

    let Some(file) = file else {
        return respond(
            &mut stream,
            404,
            "text/plain",
            b"not found",
            head_only,
            None,
            "no-store",
        );
    };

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
    let (file, content_encoding) = if accepts_gzip && !content_type.starts_with("text/html") {
        let compressed = PathBuf::from(format!("{}.gz", file.display()));
        if compressed.is_file() {
            (compressed, Some("gzip"))
        } else {
            (file, None)
        }
    } else {
        (file, None)
    };

    let mut body = fs::read(&file)?;
    if dev.is_some() && content_type.starts_with("text/html") {
        body = inject_live_reload(body);
    }

    respond(
        &mut stream,
        200,
        content_type,
        &body,
        head_only,
        content_encoding,
        cache_control,
    )
}

fn resolve(dist: &Path, path: &str) -> Option<PathBuf> {
    let relative = path.trim_start_matches('/');
    let relative = if relative.is_empty() {
        "index.html"
    } else {
        relative
    };

    let candidate = dist.join(relative);
    let canonical = candidate.canonicalize().ok()?;
    if canonical.starts_with(dist) && canonical.is_file() {
        Some(canonical)
    } else {
        None
    }
}

const LIVE_RELOAD: &str = r#"<script>
(() => {
  let seen = null;
  setInterval(async () => {
    try {
      const response = await fetch("/__rux_version", { cache: "no-store" });
      const version = await response.text();
      if (seen === null) seen = version;
      else if (seen !== version) location.reload();
    } catch (_) {}
  }, 400);
})();
</script>"#;

fn inject_live_reload(body: Vec<u8>) -> Vec<u8> {
    let html = String::from_utf8_lossy(&body);
    let injected = if let Some(index) = html.rfind("</body>") {
        format!("{}{}{}", &html[..index], LIVE_RELOAD, &html[index..])
    } else {
        format!("{html}{LIVE_RELOAD}")
    };
    injected.into_bytes()
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    head_only: bool,
    content_encoding: Option<&str>,
    cache_control: &str,
) -> Result<()> {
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
    stream.flush()?;
    Ok(())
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
