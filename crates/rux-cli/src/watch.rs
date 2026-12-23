//! Polling file watcher for `rux dev`.
//!
//! A full rebuild is cheap thanks to incremental codegen and Cargo, but we go
//! one step further: if only page sources changed, only those pages are
//! rebuilt. The build output (`.rux`, `dist`, `target`) is never watched.

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    thread,
    time::{Duration, SystemTime},
};

use anyhow::Result;

use crate::{codegen::Plan, codegen, compile};

const POLL: Duration = Duration::from_millis(350);
const DEBOUNCE: Duration = Duration::from_millis(250);

type Snapshot = BTreeMap<PathBuf, (SystemTime, u64)>;

/// Starts the rebuild loop in a background thread.
pub fn spawn(mut plan: Plan, version: Arc<AtomicU64>, release: bool, build_ssr: bool) {
    write_status(&plan.dist, false, version.load(Ordering::SeqCst));

    thread::spawn(move || {
        let mut snapshot = scan(&plan.root, &plan.app_dir);

        loop {
            thread::sleep(POLL);
            let next = scan(&plan.root, &plan.app_dir);
            if next == snapshot {
                continue;
            }

            // Editors often write several times in a row; wait for quiet.
            let mut latest = next;
            loop {
                thread::sleep(DEBOUNCE);
                let after = scan(&plan.root, &plan.app_dir);
                if after == latest {
                    break;
                }
                latest = after;
            }

            let changed = changed_paths(&snapshot, &latest);
            snapshot = latest;

            println!("rux: change detected - rebuilding");
            write_status(&plan.dist, true, version.load(Ordering::SeqCst));
            let result = rebuild(&mut plan, &changed, release).and_then(|_| {
                if build_ssr {
                    compile::build_ssr_server(&plan, release).map(|_| ())
                } else {
                    Ok(())
                }
            });

            match result {
                Ok(()) => {
                    let next = version.fetch_add(1, Ordering::SeqCst) + 1;
                    write_status(&plan.dist, false, next);
                    println!("rux: rebuilt - live reload");
                }
                Err(error) => {
                    write_status(&plan.dist, false, version.load(Ordering::SeqCst));
                    eprintln!("rux: rebuild failed: {error:#}");
                }
            }
        }
    });
}

fn rebuild(plan: &mut Plan, changed: &[PathBuf], release: bool) -> Result<()> {
    let next = codegen::generate(&plan.root, &plan.app_dir, plan.islands)?;
    let mut next = next;

    // A page was added, removed or renamed: routes and shell code changed.
    if signature(&next) != signature(plan) {
        compile::build_all(&mut next, release, false)?;
        *plan = next;
        return Ok(());
    }

    let mut pages: HashSet<String> = HashSet::new();
    let mut shell = false;
    let mut static_files = false;
    let mut full = false;

    for path in changed {
        if let Some(page) = next.pages.iter().find(|page| &page.source == path) {
            pages.insert(page.id.clone());
            static_files = true; // Tailwind may need to see new class names.
        } else if path == &next.app_dir.join("index.html")
            || path == &next.app_dir.join("tailwind.css")
        {
            static_files = true;
        } else if path == &next.app_dir.join("src/main.rs") {
            shell = true;
            static_files = true;
        } else {
            // Cargo.toml, rux.toml, rux-core, Cargo.lock, ...
            full = true;
        }
    }

    if full {
        compile::build_all(&mut next, release, false)?;
    } else {
        if shell {
            compile::build_shell(&next, release)?;
        }
        for id in pages {
            if let Some(page) = next.pages.iter().find(|page| page.id == id) {
                compile::build_page(&next, page, release)?;
            }
        }
        if static_files {
            compile::build_static(&next)?;
        }
    }

    *plan = next;
    Ok(())
}

fn signature(plan: &Plan) -> Vec<(String, String, PathBuf)> {
    plan.pages
        .iter()
        .map(|page| (page.id.clone(), page.pattern.clone(), page.source.clone()))
        .collect()
}

fn changed_paths(previous: &Snapshot, next: &Snapshot) -> Vec<PathBuf> {
    let mut changed = Vec::new();
    for (path, metadata) in next {
        if previous.get(path) != Some(metadata) {
            changed.push(path.clone());
        }
    }
    for path in previous.keys() {
        if !next.contains_key(path) {
            changed.push(path.clone());
        }
    }
    changed.sort();
    changed.dedup();
    changed
}

fn scan(root: &Path, app_dir: &Path) -> Snapshot {
    let mut snapshot = Snapshot::new();
    collect(app_dir, &mut snapshot);
    collect(&root.join("crates/rux-core/src"), &mut snapshot);
    add(&root.join("rux.toml"), &mut snapshot);
    add(&root.join("Cargo.toml"), &mut snapshot);
    snapshot
}

fn collect(dir: &Path, snapshot: &mut Snapshot) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };

        if file_type.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if matches!(
                name.as_ref(),
                "target" | "dist" | "node_modules" | ".git" | ".rux" | ".vscode"
            ) {
                continue;
            }
            collect(&path, snapshot);
        } else if file_type.is_file() {
            add(&path, snapshot);
        }
    }
}

fn add(path: &Path, snapshot: &mut Snapshot) {
    if let Ok(metadata) = fs::metadata(path) {
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        snapshot.insert(path.to_path_buf(), (modified, metadata.len()));
    }
}

/// Shared with the SSR server so the browser can show "Building…" and reload
/// when the new build is ready.
fn write_status(dist: &Path, building: bool, version: u64) {
    let _ = fs::write(
        dist.join(".rux-dev.json"),
        format!("{{\"building\":{building},\"version\":{version}}}"),
    );
}
