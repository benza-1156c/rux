use std::{
    fs,
    path::Path,
    process::Command,
};

use anyhow::{bail, Context, Result};

use crate::codegen::{Page, Plan};

pub fn build_all(plan: &Plan, release: bool) -> Result<()> {
    build_shell(plan, release)?;
    for page in &plan.pages {
        build_page(plan, page, release)?;
    }
    build_static(plan)?;

    println!(
        "rux: done -> {} ({} page chunks)",
        plan.dist.display(),
        plan.pages.len()
    );
    Ok(())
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
