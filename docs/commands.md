# Commands

`shellcraft --help` and `shellcraft <command> --help` are always current; this is the overview.

## Setup and health

| Command | What it does |
| :--- | :--- |
| `init [--force]` | write a commented default config |
| `setup` | ask a few questions, write the config, apply it |
| `apply [--shell S] [--print \| --rc]` | generate the init script and cached tables; `--rc` adds a marked block to your rc file (with a backup); `--print` shows the script |
| `path` | print the config path (`SHELLCRAFT_CONFIG` overrides it; `XDG_CONFIG_HOME` is honoured) |
| `doctor [--fix]` | check config, tools, generated script, rc wiring (`--fix` repairs missing/stale files) |
| `stats`, `bench [N] [--shell S]`, `profile` | disk use and history; shell startup time with and without your setup; zsh `zprof` |
| `uninstall [--purge]` (or the one-line `uninstall.sh`, see the README) | remove the rc block and generated files (the config is kept; `--purge` deletes the whole cache directory too) |
| `completions <shell>` | completions for shellcraft itself |
| `shellcraft` (no arguments, in a terminal) / `tui` | full-screen manager for features, plugins and themes |

## Plugins (Homebrew-style)

| Command | What it does |
| :--- | :--- |
| `search [query]` | list the official plugins and plugins from your registries |
| `install <name>...` | install plugins by name (official, a folder, `owner/repo[/folder][@rev]`, a git URL with optional `#folder`; see [plugin-distribution.md](plugin-distribution.md)); other names are tried as tools (`fzf`, `zoxide`, ...); no names installs the tools enabled in your config |
| `update [--check]` | update every installed plugin, then shellcraft itself (not when a package manager installed it); `--check` only looks for a newer shellcraft |
| `remove <name>` | remove a plugin |
| `list` | bundled and installed plugins |
| `plugin add\|update\|remove\|list\|search\|info\|link\|new\|check\|audit\|slots` | the full plugin commands (`audit` shows trust status, permissions and capabilities; `check` validates and flags hygiene warnings) |
| `registry add\|remove\|list\|update\|init\|publish\|keygen\|sign\|trust` | registries and Ed25519 signing (`sign` signs a registry folder's `index.toml` or any release file) |
| `pull <repo>` / `push -m "..."` | restore a whole setup (config and pinned plugins) from a git repository, or save it back |

Install flags for tools: `--dry-run`, `--native` (download a checksummed release instead of using a package manager).

## Daily use

| Command | What it does |
| :--- | :--- |
| `j <words>`, `ji <words>` (shell functions) | jump to a frecent or pinned directory; `ji` picks from a list. Backed by `jump add\|query\|list\|remove\|prune\|pin\|unpin\|pins` |
| `hist add\|search\|list\|stats\|suggest\|recent\|import\|prune\|scrub\|sync` | command history (Ctrl-R); `stats [--slow\|--failed\|--here]`; `import` loads zsh/bash/fish history; `prune` trims old/failed/matching entries; `scrub` removes inline secrets; `sync` merges anonymized history with the profile repo |
| `theme [name]` | list themes or switch one (recolours prompt, fzf, bat, `LS_COLORS` and shell highlighting) |
| `alias [list\|add\|remove]` | list, add or remove aliases in `shellcraft.toml` and re-apply (`[shell] alias_hints = true` reminds you when an alias exists) |
| `snip [list\|add\|remove\|pick]` | save, list, remove or fuzzy-pick reusable command snippets with `{{var}}` / `{{var:default}}` placeholders (`Alt-S` in zsh/bash/fish) |
| `tasks [--list\|--run]` *(official `tasks` plugin)* | project task picker (`package.json`, `Makefile`, `justfile`, `Cargo.toml`; `Alt-T` in zsh/bash/fish) |
| `ssh [--list\|--print]` *(official `ssh-pick` plugin)* | fuzzy-pick an SSH host from `~/.ssh/config` and connect |
| `git-pick [--checkout\|--commits]` *(official `git-pick` plugin)* | fuzzy-pick Git branches or commits (`Alt-G` in zsh/bash/fish) |
| `kill [-s SIG \| -9]` *(official `kill-pick` plugin)* | fuzzy-pick a running process and send a signal |
| `copy [file] [--pwd]` | copy stdin, a file, or `$PWD` to the system clipboard (with OSC 52 over SSH; `copypath`/`copyfile` via `shell-helpers` plugin) |
| `sandbox [--net] [--rw DIR]... -- <cmd>` | run any command inside an OS-native read-only sandbox (macOS `sandbox-exec` / Linux `bwrap`, hiding `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`) |
| `env allow\|deny\|status\|list\|export` | direnv-style trust-approved per-directory `.shellenv` loader (SHA-256 verified, upward search, `PATH_ADD`, clean enter/leave restore/unset; optional `[env_loader] auto = true`, `files = [".shellenv"]`) |
| `fix [--cmd CMD] [--exit N]` | deterministic recovery suggestion for the last failed command (wired into the `fix` shell function in zsh/bash/fish) |
| `cheat [topic]` | cheat sheets (`shellcraft` is built in, the rest come from the `cheats` plugin) |
| `pick [--query Q] [--filter Q] [--preview CMD] [--meta] [--cwd DIR]` | streaming fuzzy picker for lines on stdin with optional preview pane and `Ctrl-R` scope toggle (`all`/`here`/`ok`) |
| `files [path] [--dirs]` | list files or directories, honouring `.gitignore` |
| `ls`, `cat` | directory listing and file viewer (shell aliases `ls`, `ll`, `la`, `lt`, `cat`) |
| `suggest <word>` | closest command names in PATH (powers the command-not-found hint and `fix`) |
| `prompt --shell S [--segments-only]` | render the built-in prompt (the shells call this) |
| `complete` | completion candidates learned from `--help` (the shells call this) |

Commands added by plugins appear as `shellcraft <name>`.
