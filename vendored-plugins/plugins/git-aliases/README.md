# git-aliases

> Short git aliases: gs, gl, gd, gds, ga, gc, gp, gpl, gco, gb

- **Kind:** `feature`
- **Version:** `0.2.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install git-aliases
```

## Usage

- Adds 10 short git aliases across all supported shells (`zsh`, `bash`, `fish`, `nu`, `pwsh`).

## Aliases

| Alias | Expansion |
| :--- | :--- |
| `gs` | `git status -sb` |
| `gl` | `git log --oneline --graph --decorate -20` |
| `gd` | `git diff` |
| `gds` | `git diff --staged` |
| `ga` | `git add` |
| `gc` | `git commit` |
| `gp` | `git push` |
| `gpl` | `git pull --ff-only` |
| `gco` | `git checkout` |
| `gb` | `git branch` |

## Uninstall

```bash
shellcraft remove git-aliases
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
