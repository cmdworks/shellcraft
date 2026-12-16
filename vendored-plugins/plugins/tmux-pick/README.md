# tmux-pick

> Interactive tmux session switcher, creator, and killer (`shellcraft tmux`)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install tmux-pick
```

## Usage

- `shellcraft tmux` — fuzzy-pick and attach/switch to an existing tmux session (creates `main` if none exist)
- `shellcraft tmux <query>` — pre-filter sessions with an initial query

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft tmux` | Fuzzy-pick, attach, or create a tmux session |

## Declared Permissions

- **Executables:** `tmux`, `shellcraft`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove tmux-pick
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
