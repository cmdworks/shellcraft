# git-pick

> Interactive git branch and commit fuzzy picker with Alt-G keybinding

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install git-pick
```

## Usage

- `shellcraft git-pick` — fuzzy-pick a local or remote branch
- `shellcraft git-pick --checkout` — pick and `git checkout` the selected branch
- `shellcraft git-pick --commits` — fuzzy-pick from the last 100 commits
- `Alt-G` (`zsh`, `bash`, `fish`) — pick a branch/ref and insert it into the command line

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft git-pick` | Fuzzy-pick a git branch or commit |

## Shell Snippets

Loaded automatically into: `zsh`, `bash`, `fish`.

## Declared Permissions

- **Executables:** `git`, `shellcraft`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove git-pick
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
