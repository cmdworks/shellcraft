# gh-pick

> Fuzzy-pick GitHub pull requests and issues via `gh` (`shellcraft gh-pick`)

- **Kind:** `feature`
- **Version:** `0.1.0`
- **Plugin API:** `1`
- **License:** `GPL-3.0-or-later`

## Install

```bash
shellcraft install gh-pick
```

## Usage

- `shellcraft gh-pick pr` — fuzzy-pick an open GitHub pull request and run `gh pr checkout`
- `shellcraft gh-pick issue` — fuzzy-pick an open issue and open it in the browser (`gh issue view --web`)

## Commands

| Command | Description |
| :--- | :--- |
| `shellcraft gh-pick` | Fuzzy-pick GitHub PRs or issues (checkout or open in browser) |

## Declared Permissions

- **Executables:** `gh`, `shellcraft`
- **Network:** `yes`

## Uninstall

```bash
shellcraft remove gh-pick
```

---

[Back to all official plugins](../../README.md) · [Manifest](shellcraft-plugin.toml)
