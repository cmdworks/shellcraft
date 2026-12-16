# k8s-pick

> Kubernetes context, namespace, and pod fuzzy picker (`shellcraft k8s`) plus k/kgp/kctx/kns aliases

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install k8s-pick
```

## Usage

- `shellcraft k8s ctx` (`kctx`) — fuzzy-switch Kubernetes context
- `shellcraft k8s ns` (`kns`) — fuzzy-switch active namespace
- `shellcraft k8s logs` — fuzzy-pick a pod and stream `kubectl logs -f`

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft k8s` | Fuzzy-switch Kubernetes context, namespace, or tail pod logs |

## Aliases

| Alias | Expansion |
| :--- | :--- |
| `k` | `kubectl` |
| `kgp` | `kubectl get pods` |
| `kctx` | `shellcraft k8s ctx` |
| `kns` | `shellcraft k8s ns` |

## Declared Permissions

- **Executables:** `kubectl`, `shellcraft`
- **Network:** `yes`

## Uninstall

```bash
shellcraft remove k8s-pick
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
