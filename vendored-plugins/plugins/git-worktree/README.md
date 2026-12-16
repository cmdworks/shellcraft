# git-worktree

> Interactive git worktree switcher, creator, and pruner (`shellcraft wt`)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install git-worktree
```

## Usage

- `shellcraft wt` / `shellcraft wt pick` — fuzzy-pick a git worktree path
- `shellcraft wt list` — list all git worktrees
- `shellcraft wt add <path> [branch]` — create a new worktree
- `shellcraft wt prune` — prune stale worktree metadata

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft wt` | List, fuzzy-pick, add, or prune git worktrees |

## Declared Permissions

- **Executables:** `git`, `shellcraft`, `awk`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove git-worktree
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
