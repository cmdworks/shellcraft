# Shell support

Tested means driven in a real interactive shell in a PTY (`scripts/sweep/run.py`) on macOS (Apple silicon). Linux and Windows are verified in CI.

| Feature | zsh | bash | fish | nushell | PowerShell |
| :--- | :---: | :---: | :---: | :---: | :---: |
| Init script, config, aliases, env, keys | yes | yes | yes | yes | yes |
| Built-in prompt | yes | yes | yes | yes | yes |
| Prompt drawn in the shell, segments refreshed in the background | yes | head/tail in shell, segments sync | yes | no | no |
| `j`, `ji`, history, Ctrl-R, Ctrl-T, Alt-C | yes | yes | yes | yes | yes |
| Suggestion from history while typing | yes (computed in the shell) | no | fish's own | no | PSReadLine prediction |
| Syntax highlighting | yes, themed | no | fish's own, themed | nushell's own | PSReadLine's own, themed |
| Command-not-found hint and `fix` | yes | hint only | yes | hint | no |
| Abbreviations | yes | no | yes | no | no |
| Flag and subcommand completion from `--help` | yes | yes (bash 4.1+) | yes | no | no |
| Plugin hooks (`cd`, `post`) | yes | yes | yes | yes | yes |
| Real PTY sweep (`scripts/sweep/run.py`) | yes (25/25) | yes (22/22) | yes (23/23) | yes (20/20, 0.117) | yes (20/20, 7.7) |

Why some cells are "no": bash and nushell have no way to repaint a finished prompt from a background
process, and bash cannot draw text after the cursor, so those features would need a different
design, not a bug fix.

Per-shell notes live next to the code in `shells/<shell>/README.md`.
