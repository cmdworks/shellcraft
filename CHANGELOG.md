# Changelog

## 0.1.0-alpha.5

- Fix: layout themes no longer flash a plain prompt before the real one (zsh, fish).
- Fix: the directory is shortened so a layout prompt does not wrap on narrow terminals.
- Fix: the Theme screen previews every official theme in its own colours.
- New `untracked` option of the git segment; passionp 0.1.1 marks new files.

## 0.1.0-alpha.4

- Fuzzy channels, OMZ helpers & sync: `shellcraft ssh` (`~/.ssh/config` + `Include` host picker), `shellcraft git-pick` (`Alt-G` for branches/commits/stashes), `shellcraft kill` (process picker), `shellcraft copy` + `copypath`/`copyfile` (native clipboard + OSC 52 over SSH), double-`Esc` `sudo` toggle (`zsh`/`bash`/`fish`), `take`, `[shell] alias_hints = true` (`you-should-use`), `navi`-style `{{var}}`/`{{var:default}}` placeholders in `shellcraft snip pick`, custom `[[fix.rules]]` in `shellcraft.toml`, and `shellcraft hist sync` for cross-machine profile history merging.
- Modern terminal, sandboxing & productivity: optional `[prompt] shell_integration = true` (OSC 133 prompt/command markers + OSC 7 CWD reporting for `zsh`, `bash`, `fish`); optional `[prompt] transient = true` (`zsh`, `fish`); `shellcraft sandbox [--net] [--rw DIR] -- <cmd>` ephemeral OS-native sandbox runner (macOS `sandbox-exec` / Linux `bwrap`); `[safety] warn_secrets = true` pre-exec secret-leak guard (`zsh`, `bash`, `fish`); declarative `PATH_ADD` in `.shellenv` (cleanly restored on leave); Atuin-style `Ctrl-R` metadata display & `Ctrl-R` in-picker scope toggle (`all`/`here`/`ok` via `shellcraft pick --meta --cwd`); zero-subprocess `shellcraft tasks [--list|--run]` + `Alt-T` keybinding (`package.json`, `Makefile`, `justfile`, `Cargo.toml`); zero-subprocess bundled `terraform`, `container`, and `aws` prompt segments.
- Security and shell safety: strip ANSI/OSC terminal escapes from untrusted plugin segments, prompt strings and `--help` descriptions; owner-only (`0600`) permissions on `history.db`, `history.stamp`, `jump.tsv`, `pins.tsv`, `snippets.tsv` and `env-allow.tsv` (checked and repaired by `doctor --fix`); expanded secret filtering (`*_TOKEN=`, `*_PASSWORD=`, `Authorization: Bearer/Basic`, `user:pass@host`) plus `shellcraft hist scrub`; optional in-shell `[safety] confirm_dangerous = true` + custom `patterns = [...]` across `zsh`, `bash`, and `fish`; optional OS-native read-only sandboxing for external prompt segments (`[safety] sandbox_segments = true`, macOS `sandbox-exec` / Linux `bwrap`); direnv-style trust-approved SHA-256 `.shellenv` loader (`shellcraft env allow|deny|status|list|export`, configurable `[env_loader] files = [".shellenv"]`, upward walk, clean enter/leave restore/unset, blocks `LD_PRELOAD`/`DYLD_INSERT_LIBRARIES`/`IFS`/etc.).
- Daily productivity & multi-machine: optional `[notify] min_duration_ms` OSC 9 completion alerts (`zsh`, `bash`, `fish`); permanent `shellcraft jump pin|unpin|pins`; `shellcraft snip add|list|remove|pick` + `Alt-S` shell keybinding (`zsh`, `bash`, `fish`); `shellcraft fix [--cmd] [--exit]` wired into `fix` across `zsh`, `bash`, `fish`; `shellcraft hist search --with-meta` and `hist stats --slow|--failed|--here`; zero-subprocess bundled `kube` prompt segment; machine-local `shellcraft.local.toml` deep-merged on top of `shellcraft.toml`; CI release size & prompt latency budget gate (`scripts/bench/check-budgets.py`).

- UX and productivity: streaming stdin, `PageUp`/`PageDown` and `--preview <cmd>` pane in `shellcraft pick`; smarter `zsh` highlighting (underlines existing paths and skips option-with-value arguments after `sudo`/`env`/`xargs`); theme-derived `LS_COLORS`; optional zero-subprocess Git stash count (`[plugin.git.options] stash = "≡"`); `shellcraft alias list|add|remove`, `shellcraft doctor --fix`, `shellcraft plugin audit` + static hygiene warnings in `plugin check`, history import prompt in `shellcraft setup`, enhanced TUI theme preview, and cross-platform Windows compilation gates (`#[cfg(unix)]` + `%APPDATA%`/`%LOCALAPPDATA%`).

- Picker and multi-shell widgets: `shellcraft pick` measures terminal display columns (CJK, emoji, wide icons, control characters) and clamps long queries so lines never wrap, and opens `CONOUT$` on Windows; `Ctrl-T` and `Alt-C` shell-quote paths containing spaces across `bash`, `nushell` and `pwsh`; cancelling `Ctrl-R` or `Alt-C` in `nushell` and `pwsh` preserves the command line; `nushell` renders right-hand layout prompts and runs `cd`/`post` plugin hooks (along with `pwsh`).
- Git prompt segment: detects staged changes (index vs `HEAD`, loose and packed objects, `packed-refs`), unmerged entries and `DIRC` v4 indexes without a `git` subprocess; optional `staged` marker.
- Shells: `zsh` syntax highlighting and ghost text use the active theme's palette (`256`-colour and `24`-bit `38;2;R;G;B`), and leading-space private commands stay out of in-session suggestions; `bash` draws head/tail prompt parts in-shell, measures command duration via `PS0` (bash 5+) and keeps `--help` completion active alongside `bash-completion`; `fish` learns `--help` completions lazily for commands without a fish completion file; re-applying updates all previously generated `init.<shell>` files.
- History: `shellcraft hist import` (from `~/.zsh_history`, `~/.bash_history`, `fish_history` or a file), `shellcraft hist prune` (`--keep`, `--older-than`, `--failed`, `--matching`), and automatic skipping of inline API credential tokens.
- Plugin runtime: external segment caches store up to 64 directories instead of thrashing across terminals, throttle duplicate background refreshes, and drain large stdout without blocking.
- Releases and CI: SemVer pre-release ordering in `shellcraft update` (`alpha.10` > `alpha.3`), optional Ed25519 release signature verification (`SHELLCRAFT_RELEASE_PUBKEY`, `scripts/release.sh sign`), CI runs on `main` pushes and pull requests, `uninstall.sh` with `~/.local/bin` fallback, and one plugin per official theme (`nord`, `dracula`, `gruvbox`).

## 0.1.0-alpha.3

- Fix: zsh highlighting no longer prints "bad floating point constant" for words like `../`.
- The manager's Theme screen also lists theme plugins that are not installed yet (installed when chosen).
- Official themes live in `themes/` of the plugins repository (`passionp`, `colors`), plugins in `plugins/`.
- Themes can define a prompt layout (icons, multi-colour symbol, right prompt, lock, root, venv/AWS parts) and plugin options; new official theme `passionp`. Segment tones `[ok]` and `[err]`.

## 0.1.0-alpha.2

- Fix: the init script keeps the PATH line when shellcraft's folder is already on PATH.

## 0.1.0-alpha

First public release (alpha): expect rough edges; tested on macOS with real shells, Linux covered by CI only.

- Plugins: sources can name a folder of a repository (`owner/repo/folder`, `url#folder`); `install` and `update` read the official plugins repository (cached shallow clone, refreshed daily, newest version wins over the embedded copy); a registry can live in a folder of a repository; installs from git registries record where they came from. `SHELLCRAFT_OFFLINE=1` stops all network use. GitHub Actions: ci and release workflows.
- Repository split: the official plugins are developed in cmdworks/shellcraft-plugins and a tagged copy is embedded (`vendored-plugins/`, `scripts/sync-plugins.sh`). New docs set (`docs/`), plugin manifest JSON schema, CONTRIBUTING and SECURITY.
- Install and update: `install.sh` (checked download, default config, shell wired, PATH handled by the init script), `shellcraft update` also updates shellcraft itself (`--check` only looks), `scripts/release.sh` builds release assets and a Homebrew formula.
- Homebrew-style plugin commands: `install`, `update`, `remove`, `list`, `search`; the official plugins are built into the binary (no registry to add).
- zsh: suggestions, highlighting and the prompt run inside the shell (typing 1.6 ms, prompt 4 ms, first Tab 53 ms); fish prompt too; history on SQLite with suggestions from other terminals; signed registries; theme and cheat plugins.
- Rust rewrite: config, five shell emitters, prompt, jump, history, picker, `ls`, `cat`, themes, abbreviations, suggestions, plugins (git, versions, docker, installable), completion learned from `--help`, `install`, `setup`, `doctor`, `stats`, `bench`.
