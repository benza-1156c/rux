# Rux editor extension

Small VS Code / RSCode extension for Rux projects.

- `seo!` field completion (`title:`, `description:`, `image:`, ...)
- Rust snippets for `page` and `seo` builders

## Install without a marketplace

Copy this folder to the editor's extensions directory, or package it into a
VSIX. For RSCode:

```bash
cp -r editors/vscode ~/.rscode/extensions/rux.rux-vscode-0.1.0
# then reload the window
```

## Test

```bash
node --test editors/vscode/test/context.test.js
```
