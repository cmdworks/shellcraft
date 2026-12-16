# tasks

> Discover and fuzzy-pick project tasks (package.json, Makefile, justfile, Cargo.toml) with Alt-T

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install tasks
```

## Usage

- `shellcraft tasks` — fuzzy-pick a task from `package.json`, `Makefile`, `justfile`, or `Cargo.toml`
- `shellcraft tasks --list` — print all discovered tasks
- `shellcraft tasks --run` — pick and execute the chosen task in the project root
- `Alt-T` (`zsh`, `bash`, `fish`) — pick a task and insert it into the command line

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft tasks` | Discover and fuzzy-pick project tasks (package.json, Makefile, justfile, Cargo.toml) |

## Shell Snippets

Loaded automatically into: `zsh`, `bash`, `fish`.

## Declared Permissions

- **Executables:** `shellcraft`, `awk`, `sh`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove tasks
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
