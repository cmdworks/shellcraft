# docker

> Docker/Compose project marker with the active context; podman fallback and d, dc, dps, dsh, dlogs helpers

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `MIT`

## Install

```bash
shellcraft install docker
```

## Usage

- Shows an active Docker/Compose prompt segment whenever a `Dockerfile` or `compose.yaml` is present.
- Provides shell helpers `d`, `dc`, `dps`, `dsh`, and `dlogs` (with automatic `podman` fallback).

## Shell Snippets

Loaded automatically into: `zsh`, `bash`, `fish`.

## Prompt Segments

| Segment | Refresh TTL |
| :--- | :--- |
| `docker.main` | `default ms` |

## Uninstall

```bash
shellcraft remove docker
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
