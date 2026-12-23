mod codegen;
mod compile;
mod config;
mod init;
mod serve;
mod watch;

use std::{
    path::PathBuf,
    sync::{atomic::AtomicU64, Arc},
};

use anyhow::Result;
use clap::{Parser, Subcommand};

/// Nuxt-style file router and per-page WASM chunks for Leptos.
#[derive(Parser)]
#[command(name = "rux", version, about)]
struct Cli {
    /// Project root (contains rux.toml and the app directory).
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new Rux application in <path>.
    Init {
        /// Target directory (must be empty or missing).
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Generate app/.rux/ (route table, page entry crates, IDE view) without building.
    Prepare,
    /// Generate routes/page crates and build the shell plus every page chunk.
    Build {
        /// Build in debug mode instead of release.
        #[arg(long)]
        debug: bool,
    },
    /// Build, then serve with file watching and live reload.
    Dev {
        /// Override the port from rux.toml.
        #[arg(long)]
        port: Option<u16>,
        /// Build in release mode while developing.
        #[arg(long)]
        release: bool,
    },
    /// Serve an existing dist/ without rebuilding.
    Serve {
        /// Override the port from rux.toml.
        #[arg(long)]
        port: Option<u16>,
    },
    /// Build client chunks + the native SSR server and run it.
    Ssr {
        /// Override the port from rux.toml.
        #[arg(long)]
        port: Option<u16>,
        /// Build in release mode.
        #[arg(long)]
        release: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let root = cli.root.canonicalize()?;
    let config = config::RuxConfig::load(&root)?;
    let app_dir = root.join(&config.app.dir);

    match cli.command {
        Command::Init { path } => {
            init::create(&path)?;
        }
        Command::Prepare => {
            codegen::generate(&root, &app_dir, config.ssr.islands)?;
        }
        Command::Build { debug } => {
            let release = !(debug || config.build.debug);
            let mut plan = codegen::generate(&root, &app_dir, config.ssr.islands)?;
            compile::build_all(&mut plan, release, true)?;
            if config.ssr.enabled {
                compile::build_ssr_server(&plan, release)?;
            }
        }
        Command::Dev { port, release } => {
            let port = port.unwrap_or(config.dev.port);
            let release = release || config.dev.release;

            let mut plan = codegen::generate(&root, &app_dir, config.ssr.islands)?;
            compile::build_all(&mut plan, release, false)?;

            let version = Arc::new(AtomicU64::new(0));

            if config.ssr.enabled {
                // Nuxt-style default: `rux dev` runs the SSR server.
                let binary = compile::build_ssr_server(&plan, release)?;
                let dist = plan.dist.clone();
                watch::spawn(plan, version.clone(), release, true);
                supervise_ssr(binary, port, dist, root, version)?;
            } else {
                let dist = plan.dist.clone();
                watch::spawn(plan, version.clone(), release, false);
                serve::serve_dev(&dist, port, version)?;
            }
        }
        Command::Serve { port } => {
            serve::serve(&root.join("dist"), port.unwrap_or(config.dev.port))?;
        }
        Command::Ssr { port, release } => {
            let port = port.unwrap_or(config.ssr.port);
            let release = release || config.dev.release;

            let mut plan = codegen::generate(&root, &app_dir, config.ssr.islands)?;
            compile::build_all(&mut plan, release, false)?;
            let binary = compile::build_ssr_server(&plan, release)?;

            println!("rux: starting SSR server on http://127.0.0.1:{port}");
            let status = std::process::Command::new(binary)
                .env("RUX_PORT", port.to_string())
                .env("RUX_DIST", &plan.dist)
                .current_dir(&root)
                .status()?;
            if !status.success() {
                anyhow::bail!("SSR server exited with {status}");
            }
        }
    }

    Ok(())
}

/// Runs the SSR server and restarts it whenever the watcher rebuilds it.
fn supervise_ssr(
    binary: PathBuf,
    port: u16,
    dist: PathBuf,
    root: PathBuf,
    version: Arc<AtomicU64>,
) -> Result<()> {
    use std::{
        process::{Child, Command},
        sync::atomic::Ordering,
        time::Duration,
    };

    let start = || -> Result<Child> {
        Ok(Command::new(&binary)
            .env("RUX_PORT", port.to_string())
            .env("RUX_DIST", &dist)
            .env("RUX_DEV", "1")
            .current_dir(&root)
            .spawn()?)
    };

    let mut child = start()?;
    let mut seen = version.load(Ordering::SeqCst);

    loop {
        std::thread::sleep(Duration::from_millis(300));

        let current = version.load(Ordering::SeqCst);
        if current != seen {
            seen = current;
            let _ = child.kill();
            let _ = child.wait();
            child = start()?;
            println!("rux: SSR server restarted");
        }

        if let Some(status) = child.try_wait()? {
            if !status.success() {
                anyhow::bail!("SSR server exited with {status}");
            }
            return Ok(());
        }
    }
}
