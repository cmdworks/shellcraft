<div align="center">

<a href="#quick-start">
  <img src="docs/assets/hero.svg" alt="shellcraft terminal preview showing zero-subprocess prompt, sandbox, .shellenv, and Ctrl-R fuzzy picker" width="100%" />
</a>

<br />
<br />

**One config, one 8.5 MB Rust binary, five shells.**<br />
Prompt, SQLite history, frecency jump, fuzzy pickers, `.shellenv`, OS-native sandboxing, plugins, and themes for `zsh`, `bash`, `fish`, `nushell`, and `PowerShell`.

<br />

[![Release](https://img.shields.io/github/v/release/cmdworks/shellcraft?include_prereleases&style=flat-square&labelColor=0F172A&color=22C55E)](https://github.com/cmdworks/shellcraft/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/cmdworks/shellcraft/ci.yml?style=flat-square&labelColor=0F172A&color=22C55E)](https://github.com/cmdworks/shellcraft/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-22C55E?style=flat-square&labelColor=0F172A)](LICENSE)
[![Rust: 100% Safe](https://img.shields.io/badge/rust-unsafe__code%20forbid-38BDF8?style=flat-square&labelColor=0F172A)](Cargo.toml)
[![Shells](https://img.shields.io/badge/shells-zsh%20%7C%20bash%20%7C%20fish%20%7C%20nu%20%7C%20pwsh-334155?style=flat-square&labelColor=0F172A)](docs/shells.md)
[![Plugins](https://img.shields.io/badge/plugins-shellcraft--plugins-6366F1?style=flat-square&labelColor=0F172A)](https://github.com/cmdworks/shellcraft-plugins)

<br />

[Quick Start](#quick-start) &nbsp;&middot;&nbsp;
[Capabilities](#capabilities) &nbsp;&middot;&nbsp;
[Performance](#performance) &nbsp;&middot;&nbsp;
[Keybindings](#keybindings) &nbsp;&middot;&nbsp;
[Configuration](#configuration) &nbsp;&middot;&nbsp;
[Commands](#command-reference) &nbsp;&middot;&nbsp;
[Security](#security-model) &nbsp;&middot;&nbsp;
[License](#license)

</div>

---

## Quick Start

Install the signed release binary, generate a default `shellcraft.toml`, and wire your shell (with an automatic RC backup):

```bash
curl -fsSL https://raw.githubusercontent.com/cmdworks/shellcraft/main/install.sh | sh
```

Open a new terminal, or explore right away:

```bash
shellcraft                         # open the interactive TUI manager
shellcraft doctor                  # verify config, shell syntax, file modes, and lockfile
shellcraft install docker nord     # install official plugins and themes (works offline)
shellcraft theme nord              # switch active theme across prompt, picker, and shell
shellcraft update                  # update all plugins, then update shellcraft itself
```

> [!TIP]
> Want to test without touching your real shell config? Build from source and launch an isolated sandboxed shell:
> ```bash
> cargo build --release && scripts/try.sh zsh
> ```

---

## Capabilities

<table>
<tr>
<td width="50%" valign="top">

### Prompt & Context
- **Zero-subprocess Git** — branch, staged, dirty, packfiles, DIRC v4, stash, and submodules read natively in Rust without spawning `git`.
- **Cloud & Runtime Segments** — zero-subprocess `kube`, `aws`, `terraform`, `container`, plus background-cached `versions` (Rust, Node, Python, Go, Bun, etc.).
- **Modern Terminal Features** — `[prompt] transient = true`, right-hand prompt layouts, and `shell_integration = true` (OSC 133 command marks + OSC 7 cwd).

### Navigation & Interactive Pickers
- **Frecency Jump (`j`, `ji`)** — instant directory jumping with pinned shortcuts (`jump pin|unpin|pins`).
- **Built-in Streaming Fuzzy Picker (`pick`)** — zero external dependencies (no `fzf` or `zoxide`), supports `--preview`, ANSI sanitization, and wide Unicode widths.
- **Workflow Pickers** — `files` (`.gitignore`-aware), `tasks` (`package.json`, `Makefile`, `justfile`, `Cargo.toml`), `git-pick`, `ssh`, `kill`, and `snip` (`{{var:default}}` placeholders).

</td>
<td width="50%" valign="top">

### Security & Safety
- **OS-Native Sandboxing** — `shellcraft sandbox [--net] [--rw DIR] -- <cmd>` and `[safety] sandbox_segments = true` via macOS `sandbox-exec` / Linux `bwrap`.
- **Command & Secret Guards** — `[safety] confirm_dangerous = true` (+ custom `patterns`) and `[safety] warn_secrets = true` before execution.
- **Trust-Approved `.shellenv` / `.env`** — `direnv`-style upward walk, automatic enter/leave restore & `unset`, declarative `PATH_ADD`, SHA-256 allowlist, and dangerous-key blocking (`LD_PRELOAD`, `DYLD_INSERT_LIBRARIES`, `BASH_ENV`).
- **Signed Supply Chain** — Ed25519-signed releases & registries, SHA-256 hash-locked plugins, `plugin audit`, and `0600` private data files.

### History, Completions & Coreutils
- **SQLite History (`history.db`)** — stores exit code, cwd, and duration; `Ctrl-R` cycles `[all]` / `[here]` / `[ok]`; `hist stats --slow|--failed|--here`, `import`, `scrub`, `sync`.
- **Shell Intelligence** — inline ghost suggestions & themed syntax highlighting (`zsh`), deterministic `fix` + `[[fix.rules]]`, `[shell] alias_hints = true`, and `--help`-learned tab completions (`complete`).
- **Built-in Utilities** — `ls` (colours, tree), `cat` (syntax highlighting, byte-exact pipes), `copy` (native + OSC 52), `cheat`, and `shellcraft.local.toml` overrides.

</td>
</tr>
</table>

---

## Performance

Measured on **macOS arm64 (Apple silicon)**, release build (`target/release/shellcraft`):

| Metric | Measured | Budget / Baseline |
| :--- | :--- | :--- |
| **Single binary size (full)** | **8.54 MB** (`8,955,712` bytes) | ≤ 10.00 MB |
| **Single binary size (`--no-default-features`)** | **~4.1–6.2 MB** | core without TUI / installer / `ls` / `cat` |
| **Prompt render (net)** | **2.39 ms** (`6.06 ms` total − `3.67 ms` base) | ≤ 5.00 ms |
| **Shell startup overhead (`zsh`)** | **~5–6 ms** | ≤ 10.00 ms *(vs ~47 ms Oh My Zsh)* |
| **First Tab press (`zsh`)** | **~50 ms** | *(vs ~160 ms Oh My Zsh)* |
| **Typing latency (`zsh`)** | **1.6–1.7 ms** | in-shell fast path (zero subprocesses) |

> [!NOTE]
> Hot paths (`prompt`, `jump`, `hist`, `hook`) use **no async runtime, no network, and no TOML parsing** (reading a pre-baked `postcard` binary cache `config.bin`). Reproduce locally with `python3 scripts/bench/check-budgets.py` — see [docs/performance.md](docs/performance.md).

### Architecture Overview

```mermaid
flowchart LR
    A["shellcraft.toml + local.toml"] -->|"shellcraft apply (cold path)"| B["config.bin + init.&lt;shell&gt;"]
    B -->|"source at shell startup"| C["Shell Session (zsh / bash / fish / nu / pwsh)"]
    C -->|"hot path (&lt; 5 ms, zero TOML)"| D["prompt · jump · hist · complete · env"]
    D --> E["SQLite history.db · jump.tsv · segment cache (0600)"]
    C -->|"on-demand"| F["sandbox · tasks · git-pick · snip · tui · plugins"]
```

---

## Shell Matrix

Verified locally on macOS arm64 with **110/110 real interactive PTY tests** (`scripts/sweep/run.py`) and **1,038/1,038 end-to-end stress cases**. Linux and Windows are verified in CI.

| Capability | `zsh` 5.9 | `bash` 5.3 | `fish` 4.9 | `nu` 0.117 | `pwsh` 7.7 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| Built-in prompt & themes | Yes | Yes | Yes | Yes | Yes |
| Async / in-shell prompt fast path | Yes | In-shell | Yes | Subprocess | Subprocess |
| `j` / `ji` jump & `Ctrl-R` / `Ctrl-T` / `Alt-C` | Yes | Yes | Yes | Yes | Yes |
| `Alt-S` / `Alt-T` / `Alt-G` / `Alt-U` widgets | Yes | Yes | Yes | Commands | Commands |
| `.shellenv` auto-loader + `PATH_ADD` | Yes | Yes | Yes | Yes (list) | Yes |
| Syntax highlight & inline suggestions | Built-in | — | Native themed | Native | Native themed |
| Real PTY sweep (`scripts/sweep/run.py`) | **25/25** | **22/22** | **23/23** | **20/20** | **20/20** |

---

## Keybindings

| Shortcut | Widget | Behavior |
| :--- | :--- | :--- |
| `Ctrl-R` | History picker | Fuzzy search SQLite history; press `Ctrl-R` again to cycle `[all]` → `[here]` → `[ok]` |
| `Ctrl-T` | File picker | `.gitignore`-aware file search; inserts properly shell-quoted path |
| `Alt-C` | Directory picker | Fuzzy search subdirectories and `cd` |
| `Alt-S` | Snippet picker | Select a snippet and expand `{{var:default}}` placeholders |
| `Alt-T` | Task runner | Pick and run tasks from `package.json`, `Makefile`, `justfile`, or `Cargo.toml` |
| `Alt-G` | Git picker | Browse and insert/checkout branches and recent commits |
| `Alt-U` | Sudo toggle | Prepend or remove `sudo ` on the current command buffer |

---

## Configuration

A single declarative `shellcraft.toml` drives all five shells. Place machine-specific overrides in `shellcraft.local.toml` next to it (never synced by `push`).

```toml
[theme]
name = "nord"

[shell]
history_size = 50000
alias_hints = true

[prompt]
builtin = true
transient = true
shell_integration = true
segments = ["git", "versions", "kube", "aws", "terraform"]

[safety]
confirm_dangerous = true
warn_secrets = true
sandbox_segments = true
patterns = ["rm -rf /", "DROP DATABASE"]

[env_loader]
auto = true
files = [".shellenv"]

[aliases]
k = "kubectl"
gs = "git status -sb"

[[fix.rules]]
when = "cargo tset"
replace = "cargo test"
```

Apply any change across every previously configured shell with:

```bash
shellcraft apply
```

---

## Command Reference

<details>
<summary><strong>Setup, Health & Config Management</strong> (click to expand)</summary>

| Command | Description |
| :--- | :--- |
| `shellcraft` / `shellcraft tui` | Full-screen TUI manager for features, plugins, and themes |
| `shellcraft setup` / `init [--force]` | Interactive setup wizard or write a commented default `shellcraft.toml` |
| `shellcraft apply [--shell S] [--rc] [--print]` | Atomically generate init scripts and wire your RC file (with backup) |
| `shellcraft doctor [--fix]` | Verify config, shell syntax, `0600` file permissions, lockfile integrity, and sandbox |
| `shellcraft stats` · `shellcraft bench` | Inspect disk usage, history metrics, and real shell startup times |
| `shellcraft alias add\|remove\|list` | Manage `[aliases]` entries cleanly from the CLI |
| `shellcraft theme [name]` | List available themes or switch the active theme |
| `shellcraft update [--check]` | Update installed plugins, then self-update `shellcraft` |
| `shellcraft uninstall [--purge]` | Remove RC wiring and generated files (preserves `shellcraft.toml`) |

</details>

<details>
<summary><strong>Daily Workflow, Pickers & Security</strong> (click to expand)</summary>

| Command | Description |
| :--- | :--- |
| `j <words>` · `ji` · `jump pin\|unpin\|pins` | Frecency jump, interactive picker, and pinned shortcuts |
| `hist search\|stats\|import\|prune\|scrub\|sync` | Query, analyze (`--slow`, `--failed`, `--here`), import, scrub secrets, or sync history |
| `env allow\|deny\|status\|list\|export` | Manage trust-approved `.shellenv` / `.env` files with upward walk and `PATH_ADD` |
| `sandbox [--net] [--rw DIR] -- <cmd>` | Run any command inside an OS-native read-only, offline sandbox |
| `tasks [--list] [--run]` | Discover and run `package.json`, `Makefile`, `justfile`, and `Cargo.toml` tasks |
| `git-pick` · `ssh` · `kill` | Interactive pickers for git refs, `~/.ssh/config` hosts, and processes |
| `snip add\|list\|remove\|pick` | Manage and expand parameterized command snippets (`{{var:default}}`) |
| `fix [--cmd C] [--exit N]` | Deterministic command fixer with custom `[[fix.rules]]` |
| `ls` · `cat` · `files` · `pick` · `copy` · `cheat` | Built-in coreutils, fuzzy picker, clipboard helper (native + OSC 52), and cheat sheets |

</details>

<details>
<summary><strong>Plugins, Registries & Profile Sync</strong> (click to expand)</summary>

| Command | Description |
| :--- | :--- |
| `search [query]` · `list` | Search official/custom registries or list installed plugins |
| `install <spec>...` · `remove <name>` | Install by name, `owner/repo[@rev][#dir]`, or git URL |
| `plugin new\|check\|link\|audit` | Scaffold, validate, live-link, and security-audit plugins |
| `registry add\|remove\|update\|keygen\|sign\|trust` | Manage Ed25519-signed plugin registries |
| `pull <repo>` · `push` | Sync config and hash-locked plugin set via a git repository |

</details>

<details>
<summary><strong>Frequently Asked Questions</strong> (click to expand)</summary>

- **Does `shellcraft` require `fzf`, `zoxide`, `starship`, or `atuin`?**
  No. `shellcraft` ships its own built-in prompt, streaming fuzzy picker, frecency jump, SQLite history, `ls`, and `cat`. External tools remain optional via `[tools]`.
- **How does `.shellenv` stay safe in untrusted repositories?**
  Files are never loaded until you run `shellcraft env allow` in that directory, which records the file's SHA-256 hash. Any edit invalidates trust until re-approved, and dangerous loader variables (`LD_PRELOAD`, `DYLD_INSERT_LIBRARIES`, `BASH_ENV`, `PROMPT_COMMAND`, etc.) are always blocked.
- **How do I uninstall completely?**
  Run `shellcraft uninstall` (keeps your config), or remove everything (wiring, binary, config, history, plugins) in one command:
  ```bash
  curl -fsSL https://raw.githubusercontent.com/cmdworks/shellcraft/main/uninstall.sh | sh -s -- --all
  ```

</details>

---

## Security Model

- **Memory safety enforced at compile time:** `#![forbid(unsafe_code)]` and `clippy::unwrap_used = "deny"` across the entire workspace.
- **Private-by-default storage:** `history.db`, `jump.tsv`, `env-allow.tsv`, segment caches, and Ed25519 signing keys are written with `0600` permissions on Unix.
- **OS-native sandboxing:** `shellcraft sandbox` and `[safety] sandbox_segments = true` isolate execution with macOS `sandbox-exec` or Linux `bwrap`, denying writes and blocking reads/writes to `~/.ssh`, `~/.aws`, `~/.gnupg`, and `~/.kube`.
- **Hash-locked & signed supply chain:** Releases and registries support Ed25519 signature verification; installed plugins are SHA-256 hash-locked (including symlink targets), and permission changes during `update` always prompt for confirmation.
- **Vulnerability reporting:** See [SECURITY.md](SECURITY.md).

---

## Documentation & Build from Source

| Document | Contents |
| :--- | :--- |
| [Commands](docs/commands.md) | Complete CLI reference |
| [Configuration](docs/configuration.md) | Every `shellcraft.toml` and `shellcraft.local.toml` key |
| [Shells](docs/shells.md) | Per-shell capability matrix |
| [Plugin API](docs/plugin-api.md) | Plugin contract + [JSON Schema](docs/schema/plugin-manifest.schema.json) |
| [Plugin Distribution](docs/plugin-distribution.md) | Official registry, GitHub, git URLs, pinning, prebuilt binaries |
| [Architecture](docs/architecture.md) | Workspace layout and crate boundaries |
| [Performance](docs/performance.md) | Benchmarks and hot-path budgets |
| [Releasing](docs/releasing.md) | Signed releases, install script, Homebrew |
| [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) | Contribution guide and security policy |

```bash
# Full release build (~8.5 MB)
cargo build --release

# Minimal build without TUI, installer, ls, or cat
cargo build --release --no-default-features
```

---

## License

> [!IMPORTANT]
> **`shellcraft` is free and open source forever under the GNU General Public License v3.0 or later (`GPL-3.0-or-later`).**

You are free to use, study, share, and modify this software. Under the strong copyleft terms of **GPL-3.0-or-later**, any distributed modifications or derivative works must also be licensed under the GPL-3.0-or-later with full source code available — ensuring `shellcraft` can never be taken closed-source.

See [LICENSE](LICENSE) for the full text and [CONTRIBUTING.md](CONTRIBUTING.md) to get involved.
