# passionp

> passionp theme: icons, a red-yellow-green arrow, background jobs and command time on the right (needs a Nerd Font)

- **Kind:** `theme`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `MIT`

## Install

```bash
shellcraft install passionp
shellcraft theme passionp
```

## Palette (`[theme.passionp]`)

| Token | Value |
| :--- | :--- |
| `dir` | `36` |
| `git` | `36` |
| `duration` | `33` |
| `ok` | `32` |
| `err` | `31` |
| `dim` | `90` |
| `version` | `32` |
| `tool` | `1;34` |

## Palette (`[theme.passionp.layout]`)

| Token | Value |
| :--- | :--- |
| `left` | `["root", "venv", "aws", "dir", "segments", "symbol"]` |
| `right` | `["jobs", "duration"]` |
| `dir_prefix` | ` ` |
| `dir_lock` | ` ` |
| `symbol_ok` | `["1;31:❯", "1;33:❯", "1;32:❯"]` |
| `symbol_err` | `["1;31: {status} ❯❯❯"]` |
| `root_text` | ` ⚡ ROOT ` |
| `root_sgr` | `41;37` |
| `venv_prefix` | ` ` |
| `aws_prefix` | ` ` |
| `duration_format` | `[\U000f13ab {d}]` |
| `min_duration_ms` | `10` |
| `jobs_format` | `[ {n}]` |

## Palette (`[theme.passionp.options.git]`)

| Token | Value |
| :--- | :--- |
| `prefix` | ` ` |
| `dirty` | ` ` |
| `clean` | ` ` |

## Uninstall

```bash
shellcraft remove passionp
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
