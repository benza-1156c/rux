//! `rux.toml` project configuration.

use std::{fs, path::Path};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RuxConfig {
    pub app: AppConfig,
    pub dev: DevConfig,
    pub build: BuildConfig,
    pub ssr: SsrConfig,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Application directory, relative to the project root.
    pub dir: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dir: "app".to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct DevConfig {
    pub port: u16,
    /// Build in release mode while developing.
    pub release: bool,
}

impl Default for DevConfig {
    fn default() -> Self {
        Self {
            port: 3000,
            release: false,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct BuildConfig {
    /// Build in debug mode.
    pub debug: bool,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self { debug: false }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct SsrConfig {
    /// Run `rux dev` in SSR mode (Nuxt's default).
    pub enabled: bool,
    /// Hydrate only `#[island]` boundaries instead of the whole tree.
    pub islands: bool,
    pub port: u16,
}

impl Default for SsrConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            islands: false,
            port: 4180,
        }
    }
}

impl RuxConfig {
    /// Loads `rux.toml` from the project root, then optional overrides from
    /// `<app dir>/rux.toml`. `app.dir` is only read from the root file.
    pub fn load(root: &Path) -> Result<Self> {
        let mut config = read_optional(&root.join("rux.toml"))?.unwrap_or_default();
        let app_dir = root.join(&config.app.dir);

        if let Some(app_config) = read_optional(&app_dir.join("rux.toml"))? {
            config.dev = app_config.dev;
            config.build = app_config.build;
            config.ssr = app_config.ssr;
        }

        Ok(config)
    }
}

fn read_optional(path: &Path) -> Result<Option<RuxConfig>> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text)
        .map(Some)
        .with_context(|| format!("parsing {}", path.display()))
}
