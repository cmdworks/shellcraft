# notify-hook

> Native OS desktop notifications when a command takes 10s or longer (macOS osascript / Linux notify-send)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install notify-hook
```

## Usage

- Runs automatically after every command (`post` hook) with zero configuration.
- Sends a native OS notification (`osascript` on macOS, `notify-send` on Linux) whenever a command takes **10 seconds or longer**.

## Hooks

| Hook | Event |
| :--- | :--- |
| `notify` | `post` |

## Declared Permissions

- **Executables:** `osascript`, `notify-send`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove notify-hook
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
