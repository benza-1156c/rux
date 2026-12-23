//! `rux init`: create a new Rux application from embedded templates.
//!
//! Dependencies point at this framework checkout when it is available (or
//! when `RUX_FRAMEWORK_PATH` is set); otherwise they use the published crate
//! version.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

const PAGE: &str = r#"#[component]
pub fn Page() -> impl IntoView {
    view! {
        <section class="hero">
            <p class="kicker">"Rux"</p>
            <h1>"Welcome to your Rux app"</h1>
            <p>
                "Edit " <code>"app/src/pages/index.rs"</code>
                " and save - the dev server rebuilds."
            </p>
        </section>
    }
}
"#;

const ROOT_MANIFEST: &str = r#"[workspace]
resolver = "2"
members = ["app"]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT"

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
"#;

pub fn create(path: &Path) -> Result<()> {
    if path.exists() {
        let mut entries = fs::read_dir(path)?;
        if entries.next().is_some() {
            anyhow::bail!("{} is not empty", path.display());
        }
    } else {
        fs::create_dir_all(path)?;
    }

    let (rux_core, framework) = rux_core_dependency();

    let files: &[(&str, &str)] = &[
        ("app/Cargo.toml", include_str!("../templates/app/Cargo.toml.tpl")),
        ("app/rux.toml", include_str!("../templates/app/rux.toml")),
        ("app/index.html", include_str!("../templates/app/index.html")),
        ("app/src/main.rs", include_str!("../templates/app/src/main.rs")),
        ("app/src/lib.rs", include_str!("../templates/app/src/lib.rs")),
        (
            "app/src/layouts/default.rs",
            include_str!("../templates/app/src/layouts/default.rs"),
        ),
    ];

    for (relative, contents) in files {
        let destination = path.join(relative);
        fs::create_dir_all(destination.parent().unwrap())?;
        let contents = contents.replace("__RUX_CORE__", &rux_core);
        fs::write(&destination, contents)
            .with_context(|| format!("writing {}", destination.display()))?;
    }

    fs::create_dir_all(path.join("app/src/pages"))?;
    fs::write(path.join("app/src/pages/index.rs"), PAGE)?;

    fs::create_dir_all(path.join("public"))?;
    fs::write(path.join("public/.gitkeep"), "")?;

    fs::write(path.join("Cargo.toml"), ROOT_MANIFEST)?;
    fs::write(
        path.join(".gitignore"),
        "/target\n/dist\n/app/.rux\n/node_modules\n",
    )?;
    fs::write(
        path.join("README.md"),
        "# my-rux-app\n\n```bash\nrux prepare\nrux dev\n```\n\nPages live in `app/src/pages/`.\n",
    )?;

    println!("rux: created app at {}", path.display());
    match framework {
        Some(framework) => println!(
            "rux: using framework at {} (set RUX_FRAMEWORK_PATH to override)",
            framework.display()
        ),
        None => println!(
            "rux: using published crates v{}",
            env!("CARGO_PKG_VERSION")
        ),
    }
    println!("  cd {}", path.display());
    println!("  rux dev");
    Ok(())
}

/// Returns the `rux-core` dependency fields and, when using a local checkout,
/// its root.
fn rux_core_dependency() -> (String, Option<PathBuf>) {
    let framework = std::env::var_os("RUX_FRAMEWORK_PATH")
        .map(PathBuf::from)
        .or_else(|| {
            let root = framework_root();
            root.join("crates/rux-core/Cargo.toml")
                .is_file()
                .then_some(root)
        });

    match framework {
        Some(root) => (
            format!(
                "path = {:?}, optional = true",
                root.join("crates/rux-core").display().to_string()
            ),
            Some(root),
        ),
        None => (
            format!("version = {:?}, optional = true", env!("CARGO_PKG_VERSION")),
            None,
        ),
    }
}

/// The framework checkout that built this CLI (may not exist after install).
fn framework_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("rux-cli lives under <framework>/crates/rux-cli")
        .to_path_buf()
}
