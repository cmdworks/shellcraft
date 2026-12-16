# ssh-pick

> Fuzzy-pick an SSH host from ~/.ssh/config and connect (`shellcraft ssh`)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install ssh-pick
```

## Usage

- `shellcraft ssh` — fuzzy-pick a host from `~/.ssh/config` and connect
- `shellcraft ssh --list` — list all parsed SSH hosts with user/hostname/port metadata
- `shellcraft ssh --print` — print the chosen host alias without connecting

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft ssh` | Fuzzy-pick an SSH host from ~/.ssh/config and connect |

## Declared Permissions

- **Executables:** `ssh`, `shellcraft`, `awk`
- **Network:** `yes`

## Uninstall

```bash
shellcraft remove ssh-pick
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
