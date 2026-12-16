# shell-helpers

> Convenience shell helpers: take (mkdir + cd), copypath, and copyfile

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install shell-helpers
```

## Usage

- `take <dir>` — create `<dir>` (including parents) and `cd` into it
- `copypath` — copy `$PWD` to the system clipboard (or OSC 52 over SSH)
- `copyfile <file>` — copy `<file>` contents to the system clipboard

## Shell Snippets

Loaded automatically into: `zsh`, `bash`, `fish`.

## Uninstall

```bash
shellcraft remove shell-helpers
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
