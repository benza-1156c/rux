use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, Context, Result};
use flate2::{write::GzEncoder, Compression};

use crate::codegen::{self, Page, Plan};

pub fn build_all(plan: &mut Plan, release: bool, hash: bool) -> Result<()> {
    if hash && release {
        // Production: build pages first, hash their chunk directories, then
        // generate the shell route table with the hashed URLs.
        let pages = plan.pages.clone();
        for page in &pages {
            build_page(plan, page, release)?;
        }
        hash_pages(plan)?;
        codegen::write_routes(plan)?;
        codegen::write_manifest(plan)?;
        build_shell(plan, release)?;
    } else {
        build_shell(plan, release)?;
        for page in &plan.pages {
            build_page(plan, page, release)?;
        }
    }

    build_static(plan)?;

    println!(
        "rux: done -> {} ({} page chunks)",
        plan.dist.display(),
        plan.pages.len()
    );
    Ok(())
}

/// Rename each page chunk directory to `<id>-<content hash>` and update the
/// route table.
fn hash_pages(plan: &mut Plan) -> Result<()> {
    let pages_dir = plan.dist.join("pkg/pages");

    for page in &mut plan.pages {
        let source = pages_dir.join(&page.id);
        let hash = hash_dir(&source)?;
        let target = pages_dir.join(format!("{}-{}", page.id, hash));
        let prefix = format!("{}-", page.id);

        for entry in fs::read_dir(&pages_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&prefix) && entry.path() != target {
                fs::remove_dir_all(entry.path())?;
            }
        }
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }

        fs::rename(&source, &target)?;
        page.chunk = format!("/pkg/pages/{}-{}/{}.js", page.id, hash, page.id);
    }

    Ok(())
}

fn hash_dir(dir: &Path) -> Result<String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();

    // FNV-1a: small, stable and dependency-free.
    let mut hash: u64 = 0xcbf29ce484222325;
    for file in files {
        for byte in fs::read(&file)? {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    Ok(format!("{hash:016x}"))
}

pub fn build_shell(plan: &Plan, release: bool) -> Result<()> {
    let profile = if release { "release" } else { "debug" };
    let target_dir = plan.root.join("target");
    let target = "wasm32-unknown-unknown";

    fs::create_dir_all(&plan.dist)?;

    println!("rux: building shell (app)");
    let mut shell = Command::new("cargo");
    shell
        .arg("build")
        .arg("-p")
        .arg("app")
        .arg("--target")
        .arg(target)
        .arg("--target-dir")
        .arg(&target_dir)
        .current_dir(&plan.root);
    if release {
        shell.arg("--release");
    }
    run(&mut shell)?;

    let shell_wasm = target_dir.join(target).join(profile).join("app.wasm");
    ensure_file(&shell_wasm)?;

    let shell_out = plan.dist.join("pkg/app");
    fs::create_dir_all(&shell_out)?;
    run(Command::new("wasm-bindgen")
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(&shell_out)
        .arg("--out-name")
        .arg("app")
        .arg(&shell_wasm))?;
    if release {
        optimize_wasm(&shell_out.join("app_bg.wasm"))?;
    }

    Ok(())
}

pub fn build_page(plan: &Plan, page: &Page, release: bool) -> Result<()> {
    let profile = if release { "release" } else { "debug" };
    let target_dir = plan.root.join("target");
    let target = "wasm32-unknown-unknown";

    println!("rux: building page {} ({})", page.pattern, page.id);
    let crate_dir = plan.gen_dir.join("pages").join(&page.id);
    let manifest = crate_dir.join("Cargo.toml");

    let mut cargo = Command::new("cargo");
    cargo
        .arg("build")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--target")
        .arg(target)
        .arg("--target-dir")
        .arg(&target_dir)
        .current_dir(&crate_dir);
    if release {
        cargo.arg("--release");
    }
    run(&mut cargo)?;

    let wasm = target_dir
        .join(target)
        .join(profile)
        .join(format!("rux_page_{}.wasm", page.id));
    ensure_file(&wasm)?;

    let out = plan.dist.join("pkg/pages").join(&page.id);
    fs::create_dir_all(&out)?;
    run(Command::new("wasm-bindgen")
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(&out)
        .arg("--out-name")
        .arg(&page.id)
        .arg(&wasm))?;
    if release {
        optimize_wasm(&out.join(format!("{}_bg.wasm", page.id)))?;
    }

    Ok(())
}

/// Builds the native SSR server binary and returns its path.
pub fn build_ssr_server(plan: &Plan, release: bool) -> Result<PathBuf> {
    build_hydrate(plan, release)?;

    let target_dir = plan.root.join("target");
    let crate_dir = plan.gen_dir.join("ssr-server");
    let manifest = crate_dir.join("Cargo.toml");

    let mut command = Command::new("cargo");
    command
        .arg("build")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target_dir)
        .current_dir(&crate_dir);
    if release {
        command.arg("--release");
    }
    run(&mut command)?;

    let profile = if release { "release" } else { "debug" };
    let binary = target_dir.join(profile).join("rux-ssr-server");
    ensure_file(&binary)?;
    Ok(binary)
}

pub fn build_static(plan: &Plan) -> Result<()> {
    let has_tailwind = build_tailwind(plan)?;
    fs::copy(plan.app_dir.join("index.html"), plan.dist.join("index.html"))
        .context("copying app/index.html")?;
    if has_tailwind {
        inject_styles_link(&plan.dist.join("index.html"))?;
    }
    // Nuxt convention: public/ at the project root. app/public is kept for
    // backwards compatibility.
    copy_dir(&plan.root.join("public"), &plan.dist)?;
    copy_dir(&plan.app_dir.join("public"), &plan.dist)?;
    if plan.gen_dir.join("manifest.json").exists() {
        fs::copy(
            plan.gen_dir.join("manifest.json"),
            plan.dist.join("rux-manifest.json"),
        )?;
    }
    compress_dir(&plan.dist)?;
    Ok(())
}

/// Precompresses static assets so the server can serve `<file>.gz` when the
/// browser accepts gzip.
fn compress_dir(dir: &Path) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            compress_dir(&path)?;
            continue;
        }

        let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
            continue;
        };
        if !matches!(
            extension,
            "html" | "js" | "mjs" | "wasm" | "css" | "json" | "svg" | "txt"
        ) {
            continue;
        }

        let gz = path.with_extension(format!("{extension}.gz"));
        if let (Ok(source), Ok(compressed)) = (fs::metadata(&path), fs::metadata(&gz)) {
            if let (Ok(source), Ok(compressed)) =
                (source.modified(), compressed.modified())
            {
                if compressed >= source {
                    continue;
                }
            }
        }

        let bytes = fs::read(&path)?;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&bytes)?;
        fs::write(&gz, encoder.finish()?)?;
    }
    Ok(())
}

/// Builds the hydration entry (`app/.rux/hydrate`) into `dist/pkg/hydrate`.
fn build_hydrate(plan: &Plan, release: bool) -> Result<()> {
    let target_dir = plan.root.join("target");
    let target = "wasm32-unknown-unknown";
    let profile = if release { "release" } else { "debug" };
    let crate_dir = plan.gen_dir.join("hydrate");
    let manifest = crate_dir.join("Cargo.toml");

    let mut cargo = Command::new("cargo");
    cargo
        .arg("build")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--target")
        .arg(target)
        .arg("--target-dir")
        .arg(&target_dir)
        .current_dir(&crate_dir)
        // Required by wasm-split, and keep the funcref table exported.
        .env(
            "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS",
            "-Clink-arg=--emit-relocs -Clink-arg=--export-table",
        );
    if release {
        cargo.arg("--release");
    }
    run(&mut cargo)?;

    let wasm = target_dir
        .join(target)
        .join(profile)
        .join("rux_hydrate.wasm");
    ensure_file(&wasm)?;

    // Split the raw WASM before wasm-bindgen, so the split loader can share the
    // main module's memory and funcref table.
    let split_dir = target_dir.join("rux-split").join("hydrate");
    if split_dir.exists() {
        fs::remove_dir_all(&split_dir)?;
    }
    fs::create_dir_all(&split_dir)?;
    run(Command::new("wasm-split-cli")
        .arg(&wasm)
        .arg(&split_dir)
        .arg("--target")
        .arg("web")
        .arg("--out-name")
        .arg("hydrate")
        .arg("--cost-model")
        .arg("none"))?;

    let split_main = split_dir.join("hydrate.wasm");
    ensure_file(&split_main)?;

    let out = plan.dist.join("pkg/hydrate");
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    fs::create_dir_all(&out)?;
    run(Command::new("wasm-bindgen")
        .arg("--keep-lld-exports")
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(&out)
        .arg("--out-name")
        .arg("hydrate")
        .arg(&split_main))?;

    // The split modules and their loader sit next to the wasm-bindgen glue.
    for entry in fs::read_dir(&split_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "hydrate.wasm" {
            continue;
        }
        if name == "__wasm_split.js" || name.ends_with(".wasm") {
            fs::copy(entry.path(), out.join(name))?;
        }
    }

    if release {
        optimize_wasm(&out.join("hydrate_bg.wasm"))?;
    }
    compress_dir(&out)?;

    Ok(())
}

fn run(command: &mut Command) -> Result<()> {
    println!("  $ {:?}", command);
    let status = command
        .status()
        .with_context(|| format!("failed to spawn {:?}", command))?;
    if !status.success() {
        bail!("command failed with {status}: {:?}", command);
    }
    Ok(())
}

fn ensure_file(path: &Path) -> Result<()> {
    if !path.is_file() {
        bail!("expected build artifact at {}", path.display());
    }
    Ok(())
}

/// Shrink a wasm-bindgen output with Binaryen, when available.
fn optimize_wasm(path: &Path) -> Result<()> {
    let available = Command::new("wasm-opt")
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    if !available {
        println!(
            "rux: wasm-opt not found; skipping optimization of {}",
            path.display()
        );
        return Ok(());
    }

    let temp = path.with_extension("optimized.wasm");
    run(Command::new("wasm-opt")
        .arg("-Oz")
        .arg("--strip-debug")
        .arg("-o")
        .arg(&temp)
        .arg(path))?;
    fs::rename(&temp, path)?;
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let source = entry.path();
        let destination = to.join(entry.file_name());
        if source.is_dir() {
            copy_dir(&source, &destination)?;
        } else {
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::copy(&source, &destination)?;
        }
    }
    Ok(())
}

/// Compiles `app/tailwind.css` when it exists. Returns whether a stylesheet
/// was produced.
fn build_tailwind(plan: &Plan) -> Result<bool> {
    let input = plan.app_dir.join("tailwind.css");
    if !input.is_file() {
        return Ok(false);
    }

    let output = plan.dist.join("styles.css");
    let mut command = tailwind_command()?;
    command
        .arg("-i")
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .arg("--minify")
        .current_dir(&plan.app_dir);

    println!("rux: building Tailwind CSS");
    run(&mut command)?;
    Ok(true)
}

fn tailwind_command() -> Result<Command> {
    // Escape hatch for custom setups.
    if let Ok(custom) = std::env::var("RUX_TAILWIND_CMD") {
        let mut parts = custom.split_whitespace();
        let program = parts
            .next()
            .context("RUX_TAILWIND_CMD is set but empty")?;
        let mut command = Command::new(program);
        command.args(parts);
        return Ok(command);
    }

    if in_path("tailwindcss") {
        return Ok(Command::new("tailwindcss"));
    }
    if in_path("bunx") {
        let mut command = Command::new("bunx");
        command.arg("@tailwindcss/cli");
        return Ok(command);
    }
    if in_path("npx") {
        let mut command = Command::new("npx");
        command.arg("@tailwindcss/cli");
        return Ok(command);
    }

    bail!(
        "app/tailwind.css exists but no Tailwind CLI was found. \
         Install it (bun add -d @tailwindcss/cli / npm i -D @tailwindcss/cli) \
         or set RUX_TAILWIND_CMD."
    )
}

fn in_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let candidate = dir.join(program);
                candidate.is_file()
            })
        })
        .unwrap_or(false)
}

/// Adds the Tailwind stylesheet to the copied index.html once.
fn inject_styles_link(index: &Path) -> Result<()> {
    let html = fs::read_to_string(index)?;
    if html.contains("href=\"/styles.css\"") {
        return Ok(());
    }
    let html = html.replacen(
        "</head>",
        "    <link rel=\"stylesheet\" href=\"/styles.css\" />\n  </head>",
        1,
    );
    fs::write(index, html)?;
    Ok(())
}
