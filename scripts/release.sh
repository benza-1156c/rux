#!/usr/bin/env bash
# Bump the workspace version, commit, tag, and push.
# The v* tag triggers .github/workflows/publish.yml, which publishes the crates.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <version>   e.g. $0 0.1.1" >&2
  exit 1
fi

version="$1"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
  echo "invalid version: $version" >&2
  exit 1
fi

if ! git diff --quiet || ! git diff --cached --quiet; then
  echo "working tree is not clean" >&2
  exit 1
fi

current=$(cargo pkgid -p rux-cli | sed 's/.*#//')
if [ "$current" = "$version" ]; then
  echo "rux-cli is already $version" >&2
  exit 1
fi

if git rev-parse "v$version" >/dev/null 2>&1; then
  echo "tag v$version already exists" >&2
  exit 1
fi

# First version line in Cargo.toml is [workspace.package].version.
sed -i -E "0,/^version = \"[^\"]+\"/s//version = \"$version\"/" Cargo.toml
cargo check -q -p rux-cli

git add -A
git commit -m "release v$version"
git tag "v$version"
git push origin main
git push origin "v$version"

echo "pushed v$version - GitHub Actions will publish the crates"
