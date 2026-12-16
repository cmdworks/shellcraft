# docker-pick

> Interactive Docker/Podman container picker for shell, logs, restart, or stop (`shellcraft dpick`)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install docker-pick
```

## Usage

- `shellcraft dpick` / `shellcraft dpick sh` — fuzzy-pick a running container and open a shell
- `shellcraft dpick logs` — tail logs (`--tail 100 -f`) for the selected container
- `shellcraft dpick restart` / `shellcraft dpick stop` — restart or stop a container

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft dpick` | Fuzzy-pick a Docker/Podman container to shell into, tail logs, restart, or stop |

## Declared Permissions

- **Executables:** `docker`, `podman`, `shellcraft`
- **Network:** `no`

## Uninstall

```bash
shellcraft remove docker-pick
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
