<div align="center">

# ⚡ shellcraft

**A fast, single-binary, security-first shell customization tool.**<br>
One config for `zsh`, `bash`, `fish`, `nushell`, and `PowerShell` — prompt, history, navigation, pickers, `.shellenv`, sandboxing, plugins, and themes in one 8.5 MB Rust binary.

[![release](https://img.shields.io/github/v/release/cmdworks/shellcraft?include_prereleases&label=release&color=orange)](https://github.com/cmdworks/shellcraft/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/cmdworks/shellcraft/ci.yml?label=CI)](https://github.com/cmdworks/shellcraft/actions/workflows/ci.yml)
[![license: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
![built with Rust](https://img.shields.io/badge/built%20with-Rust-orange?logo=rust)
![shells](https://img.shields.io/badge/shells-zsh%20·%20bash%20·%20fish%20·%20nushell%20·%20pwsh-informational)
[![plugins](https://img.shields.io/badge/plugins-shellcraft--plugins-8A2BE2)](https://github.com/cmdworks/shellcraft-plugins)

[Install](#-install) · [Features](#-features) · [Keybindings](#-keybindings) · [Commands](#-commands) · [Security](#-security--safety) · [Plugins](#-plugins-and-themes) · [Docs](#-documentation) · [License](#-license)

</div>

```text
…/code/app  main ✔  rs stable ❯❯❯                                         [󰎫 1.2s]
```

<sub>Built-in zero-subprocess prompt with git status, runtime/cloud segments, right-hand duration, and full theme support.</sub>

---

## 🚀 Install

```bash
curl -fsSL https://raw.githubusercontent.com/cmdworks/shellcraft/main/install.sh | sh
```

Downloads a signed release into `~/.local/bin`, writes a commented `shellcraft.toml`, and wires your shell with a backup. Open a new terminal and you are ready. Or build from source with `cargo build --release`.

```bash
shellcraft doctor                  # check config, init script syntax, permissions, and lockfile
shellcraft install docker nord     # add official plugins & themes by name (works offline too)
shellcraft theme passionp          # switch theme
shellcraft update                  # update all plugins, then shellcraft itself
```

> **Shell coverage:** Verified on macOS (Apple silicon) with real interactive PTY sessions across all
> 5 shells (`zsh 5.9`, `bash 5.3`, `fish 4.9`, `nu 0.117`, `PowerShell 7.7` — 110/110 PTY tests and
> 1,038/1,038 stress cases passing). Linux and Windows are verified in CI. See
> [docs/shells.md](docs/shells.md) for the full feature matrix.

---

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

**🎯 Zero-Subprocess Prompt**
- Native git status (branch, staged, dirty, packfiles, DIRC v4, stash, submodules) without spawning `git`.
- Zero-subprocess `kube`, `aws`, `terraform`, `container`, and cached runtime `versions` segments.
- Optional `[prompt] transient = true` and terminal integration (`shell_integration = true`: OSC 133 + OSC 7).

**🧭 Navigation & Interactive Pickers**
- Frecency directory jump (`j`, `ji`) with pinned shortcuts (`jump pin|unpin|pins`).
- Built-in streaming fuzzy picker (`pick` with `--preview`), git-aware `files`, `tasks` (`package.json`, `Makefile`, `justfile`, `Cargo.toml`), `git-pick`, `ssh`, `kill`, and `snip` (`{{var:default}}` placeholders).
- Zero external dependencies — no `fzf` or `zoxide` required.

**📜 SQLite History & Intelligence**
- Records exit code, directory, and duration in `history.db` (`0600`).
- `Ctrl-R` fuzzy search with live scope toggle (`[all]` / `[here]` / `[ok]`), `hist stats --slow|--failed|--here`, `hist import|prune|scrub|sync`.
- Inline ghost suggestions & syntax highlighting (zsh), `fix` command corrector + custom `[[fix.rules]]`, `[shell] alias_hints = true`.

</td>
<td width="50%" valign="top">

**🔒 Security & Safety Built In**
- **OS-native sandboxing:** `shellcraft sandbox [--net] [--rw DIR] -- <cmd>` and `[safety] sandbox_segments = true` (macOS `sandbox-exec` / Linux `bwrap`).
- **Command & secret guards:** `[safety] confirm_dangerous = true` (+ custom `patterns`) and `[safety] warn_secrets = true`.
- **Trust-approved `.shellenv` / `.env`:** `direnv`-style upward walk with enter/leave restore & `unset`, declarative `PATH_ADD`, SHA-256 allowlist, and dangerous-key blocking (`LD_PRELOAD`, `DYLD_INSERT_LIBRARIES`, `BASH_ENV`, etc.).
- Ed25519 signed releases & registries, SHA-256 hash-locked plugins, and `plugin audit`.

**🧩 Plugins, Themes & Coreutils**
- Versioned plugin API v1: prompt segments, commands, hooks, shell snippets, themes, cheat sheets, aliases, and prebuilt binaries.
- Built-in `ls` (colours, tree, Unicode display widths), `cat` (syntax highlighting, binary detection, byte-exact pipes), `copy` (native clipboard + OSC 52), `cheat`, and `--help`-learned tab completion (`complete`).
- Machine-local overrides via `shellcraft.local.toml` and git-backed profile sync (`pull` / `push`).

</td>
</tr>
</table>

---

## ⚡ Performance

Measured on macOS arm64 (Apple silicon, release build):

| Metric | shellcraft | Budget / Comparison |
| :--- | :--- | :--- |
| **Single binary size** | **8.54 MB** (~4 MB `--no-default-features`) | budget ≤ 10 MB |
| **Prompt render (net)** | **2.39 ms** | budget ≤ 5 ms |
| **Shell startup overhead (zsh)** | **~5–6 ms** | budget ≤ 10 ms (vs ~47 ms Oh My Zsh) |
| **First Tab press (zsh)** | **~50 ms** | vs ~160 ms Oh My Zsh |
| **Typing latency (zsh)** | **1.6–1.7 ms** | in-shell fast path (zero subprocesses) |

<sub>Method and reproducible benchmarks: [docs/performance.md](docs/performance.md) and `scripts/bench/check-budgets.py`.</sub>

---

## ⌨️ Keybindings

| Key | Action |
| :--- | :--- |
| `Ctrl-R` | Fuzzy history search (`Ctrl-R` again cycles `[all]` → `[here]` → `[ok]`) |
| `Ctrl-T` | Fuzzy file picker (respects `.gitignore`, inserts shell-quoted path) |
| `Alt-C` | Fuzzy directory picker and `cd` |
| `Alt-S` | Interactive snippet picker (`{{var:default}}` placeholder expansion) |
| `Alt-T` | Project task runner (`package.json`, `Makefile`, `justfile`, `Cargo.toml`) |
| `Alt-G` | Interactive git branch / commit picker (`git-pick`) |
| `Alt-U` | Toggle `sudo` prefix on the current command line |

---

## 🛠 Commands

Run `shellcraft --help` for the live summary or read [docs/commands.md](docs/commands.md).

**Setup, config & health**

| Command | What it does |
| :--- | :--- |
| `shellcraft` / `tui` | Full-screen TUI manager for features, plugins, and themes |
| `setup` / `init` | Interactive wizard or commented default `shellcraft.toml` |
| `apply [--rc]` | Generate shell init scripts (atomically) and wire your RC file with backup |
| `doctor [--fix]` | Validate config, shell syntax, file permissions, lockfile integrity, and sandbox |
| `stats` · `bench` | Inspect disk usage, history stats, and real shell startup times |
| `alias add\|remove\|list` | Manage aliases in `shellcraft.toml` cleanly from the CLI |
| `theme [name]` | List or switch active theme |
| `update [--check]` | Update all installed plugins, then update `shellcraft` itself |
| `uninstall [--purge]` | Remove RC wiring and generated files (keeps `shellcraft.toml`) |

**Daily workflow & security**

| Command | What it does |
| :--- | :--- |
| `j <words>` · `ji` · `jump pin` | Frecency jump, interactive jump list, and pinned directory shortcuts |
| `hist search\|stats\|import\|scrub\|sync` | Search, analyze, import, scrub secrets, or sync SQLite history |
| `env allow\|deny\|status\|list\|export` | Trust-approved `.shellenv` / `.env` loader with `PATH_ADD` and restore/unset |
| `sandbox [--net] [--rw DIR] -- <cmd>` | Run any command inside an OS-native read-only/offline sandbox |
| `tasks` · `git-pick` · `ssh` · `kill` | Interactive pickers for project tasks, git refs, SSH hosts, and processes |
| `snip add\|list\|remove\|pick` | Reusable parameterized command snippets (`{{var:default}}`) |
| `fix` | Deterministic typo, flag, permission, and custom-rule command fixer |
| `ls` · `cat` · `files` · `pick` · `copy` · `cheat` | Built-in coreutils, clipboard helper (native + OSC 52), and cheat sheets |

**Plugins & profiles**

| Command | What it does |
| :--- | :--- |
| `search [query]` · `list` | Search official/custom registries or list installed plugins |
| `install <spec>...` · `remove <name>` | Install by name, `owner/repo[@rev][#dir]`, or git URL |
| `plugin new\|check\|link\|audit` | Scaffold, validate, live-link, and security-audit plugins |
| `registry keygen\|sign\|trust` | Create and verify Ed25519-signed plugin registries |
| `pull <repo>` · `push` | Sync your config and hash-locked plugin set via a git repository |

---

## 🔒 Security & Safety

- **No `unsafe` Rust** (`unsafe_code = "forbid"`, `unwrap_used = "deny"` workspace-wide).
- **Private data files** (`history.db`, `jump.tsv`, `env-allow.tsv`, segment caches, signing keys) are created with `0600` owner-only permissions on Unix.
- **Sandboxed execution:** `shellcraft sandbox` and `[safety] sandbox_segments = true` isolate processes using macOS `sandbox-exec` or Linux `bwrap` (blocking writes and sensitive dirs like `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`).
- **Signed & hash-locked supply chain:** Releases and registries support Ed25519 signatures; plugins are SHA-256 hash-locked, and permission changes on `update` always require explicit confirmation.
- **Audit & reporting:** See [SECURITY.md](SECURITY.md) for the security model and disclosure process.

---

## 🧩 Plugins and Themes

Official plugins and themes live in **[cmdworks/shellcraft-plugins](https://github.com/cmdworks/shellcraft-plugins)** and are also bundled inside the binary so `install` works offline.

```bash
shellcraft install docker git-aliases cheats
shellcraft install passionp && shellcraft theme passionp
shellcraft install someone/their-plugin@v1.2
```

---

## 🧹 Update and Uninstall

```bash
shellcraft update
shellcraft uninstall                 # keeps your config
```

Remove everything (wiring, binary, config, history, plugins) in one line:

```bash
curl -fsSL https://raw.githubusercontent.com/cmdworks/shellcraft/main/uninstall.sh | sh -s -- --all
```

---

## 🔧 Build from Source

```bash
cargo build --release
target/release/shellcraft init && target/release/shellcraft apply --rc
```

- Minimal build (no TUI, installer, or `ls`/`cat`): `cargo build --release --no-default-features`
- Try in a throw-away shell without touching your config: `scripts/try.sh zsh`

---

## 📚 Documentation

| Document | Contents |
| :--- | :--- |
| [Commands](docs/commands.md) | Complete CLI reference |
| [Configuration](docs/configuration.md) | Every `shellcraft.toml` & `shellcraft.local.toml` option |
| [Shells](docs/shells.md) | Per-shell capability matrix |
| [Plugin API](docs/plugin-api.md) | Plugin contract + [JSON schema](docs/schema/plugin-manifest.schema.json) |
| [Plugin distribution](docs/plugin-distribution.md) | Official, GitHub, git URLs, pinning, prebuilt binaries |
| [Architecture](docs/architecture.md) | Workspace & crate structure |
| [Performance](docs/performance.md) | Benchmarks & hot-path budgets |
| [Releasing](docs/releasing.md) | Release process, install script, Homebrew |
| [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) | Contributing guide and security policy |

---

## 📜 License

**GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE).

`shellcraft` is licensed under the **GNU GPL v3.0** specifically so that it **remains free and open source forever**: anyone is free to use, study, share, and modify it, and any distributed modifications or derivative works must also be released as open source under the same license.

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
