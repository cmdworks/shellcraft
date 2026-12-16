# kill-pick

> Fuzzy-pick a running process and send a signal (`shellcraft kill`)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install kill-pick
```

## Usage

- `shellcraft kill` — fuzzy-pick a running process and send `SIGTERM`
- `shellcraft kill -9` — send `SIGKILL` to the selected process
- `shellcraft kill -s HUP` — send a custom signal

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft kill` | Fuzzy-pick a running process and send a signal |

## Declared Permissions

- **Executables:** `ps`, `kill`, `shellcraft`, `awk`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove kill-pick
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
