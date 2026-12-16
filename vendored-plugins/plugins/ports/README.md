# ports

> Interactive listening TCP/UDP port viewer and process killer (`shellcraft ports`)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install ports
```

## Usage

- `shellcraft ports` — fuzzy-pick a listening TCP port (prints owning PID)
- `shellcraft ports --list` — list all listening TCP ports with process & user
- `shellcraft ports --kill` — pick a listening port and send `SIGTERM` to its owning PID

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft ports` | List or fuzzy-pick listening network ports (and optionally kill the owning PID) |

## Declared Permissions

- **Executables:** `lsof`, `ss`, `kill`, `shellcraft`, `awk`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove ports
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
