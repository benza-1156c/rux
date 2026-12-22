mod codegen;
mod compile;
mod config;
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
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let root = cli.root.canonicalize()?;
    let config = config::RuxConfig::load(&root)?;
    let app_dir = root.join(&config.app.dir);

    match cli.command {
        Command::Prepare => {
            codegen::generate(&root, &app_dir)?;
        }
        Command::Build { debug } => {
            let plan = codegen::generate(&root, &app_dir)?;
            compile::build_all(&plan, !(debug || config.build.debug))?;
        }
        Command::Dev { port, release } => {
            let port = port.unwrap_or(config.dev.port);
            let release = release || config.dev.release;

            let plan = codegen::generate(&root, &app_dir)?;
            compile::build_all(&plan, release)?;

            let version = Arc::new(AtomicU64::new(0));
            let dist = plan.dist.clone();
            watch::spawn(plan, version.clone(), release);
            serve::serve_dev(&dist, port, version)?;
        }
        Command::Serve { port } => {
            serve::serve(&root.join("dist"), port.unwrap_or(config.dev.port))?;
        }
    }

    Ok(())
}
