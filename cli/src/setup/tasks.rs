//! `shellcraft tasks`: zero-subprocess project task discovery (`package.json`, `Makefile`,
//! `justfile`, `Cargo.toml`) with fuzzy picker and optional `--run`.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Result};
use clap::Args;

#[derive(Args)]
pub struct TasksArgs {
    /// Print all detected tasks without opening the picker
    #[arg(long)]
    pub list: bool,
    /// Execute the chosen task instead of printing its command
    #[arg(long)]
    pub run: bool,
    /// Initial filter query for the picker
    #[arg(long)]
    pub query: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub source: &'static str,
    pub name: String,
    pub command: String,
}

/// Detect project tasks in `dir` without spawning any subprocesses.
pub fn discover(dir: &Path) -> Vec<Task> {
    let mut out = Vec::new();
    if let Ok(text) = fs::read_to_string(dir.join("package.json")) {
        let runner = if dir.join("pnpm-lock.yaml").is_file() {
            "pnpm run"
        } else if dir.join("yarn.lock").is_file() {
            "yarn"
        } else if dir.join("bun.lockb").is_file() || dir.join("bun.lock").is_file() {
            "bun run"
        } else {
            "npm run"
        };
        for name in parse_package_json_scripts(&text) {
            let safe = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.' | '/'));
            let arg = if safe {
                name.clone()
            } else {
                format!("'{}'", name.replace('\'', "'\\''"))
            };
            out.push(Task {
                source: "npm",
                command: format!("{runner} {arg}"),
                name,
            });
        }
    }
    for mf in ["Makefile", "makefile", "GNUmakefile"] {
        if let Ok(text) = fs::read_to_string(dir.join(mf)) {
            for target in parse_makefile(&text) {
                out.push(Task {
                    source: "make",
                    command: format!("make {target}"),
                    name: target,
                });
            }
            break;
        }
    }
    for jf in ["justfile", "Justfile", ".justfile"] {
        if let Ok(text) = fs::read_to_string(dir.join(jf)) {
            for recipe in parse_justfile(&text) {
                out.push(Task {
                    source: "just",
                    command: format!("just {recipe}"),
                    name: recipe,
                });
            }
            break;
        }
    }
    if dir.join("Cargo.toml").is_file() {
        for (name, cmd) in [
            ("build", "cargo build"),
            ("test", "cargo test"),
            ("run", "cargo run"),
            ("clippy", "cargo clippy"),
        ] {
            out.push(Task {
                source: "cargo",
                name: name.to_string(),
                command: cmd.to_string(),
            });
        }
    }
    out
}

/// Lightweight parser for top-level `"scripts": { "name": "..." }` in `package.json`.
pub fn parse_package_json_scripts(text: &str) -> Vec<String> {
    let mut search = text;
    let mut open_body: Option<&str> = None;
    while let Some(pos) = search.find("\"scripts\"") {
        let after = &search[pos + "\"scripts\"".len()..];
        let trimmed = after.trim_start();
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            if let Some(after_brace) = after_colon.trim_start().strip_prefix('{') {
                open_body = Some(after_brace);
                break;
            }
        }
        search = after;
    }
    let Some(mut body) = open_body else {
        return Vec::new();
    };
    let mut depth = 1usize;
    let mut end = body.len();
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in body.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = idx;
                    break;
                }
            }
            _ => {}
        }
    }
    body = &body[..end];
    let mut names = Vec::new();
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    let mut expecting_key = true;
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == ',') {
            if chars[i] == ',' {
                expecting_key = true;
            }
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        if chars[i] == '"' {
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                }
                s.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if expecting_key && i < chars.len() && chars[i] == ':' {
                if !s.is_empty() {
                    names.push(s);
                }
                expecting_key = false;
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    names
}

/// Extract public targets (`target:`) from a Makefile.
pub fn parse_makefile(text: &str) -> Vec<String> {
    let mut targets = Vec::new();
    for line in text.lines() {
        if line.starts_with([' ', '\t', '#', '.']) || line.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once(':') else {
            continue;
        };
        if rhs.starts_with('=') || lhs.contains(['=', '$', '%', '/']) {
            continue;
        }
        for tok in lhs.split_whitespace() {
            if !tok.starts_with(['.', '_'])
                && tok
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                && !targets.iter().any(|t| t == tok)
            {
                targets.push(tok.to_string());
            }
        }
    }
    targets
}

/// Extract public recipe names from a justfile.
pub fn parse_justfile(text: &str) -> Vec<String> {
    let mut recipes = Vec::new();
    let mut next_private = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if trimmed[1..trimmed.len() - 1]
                .split(',')
                .any(|attr| attr.trim() == "private")
            {
                next_private = true;
            }
            continue;
        }
        if line.starts_with([' ', '\t', '#']) || line.is_empty() {
            continue;
        }
        let body = line.strip_prefix('@').unwrap_or(line);
        let Some((lhs, rhs)) = body.split_once(':') else {
            next_private = false;
            continue;
        };
        if rhs.starts_with('=') {
            next_private = false;
            continue;
        }
        let is_priv = next_private;
        next_private = false;
        if is_priv {
            continue;
        }
        let Some(name) = lhs.split_whitespace().next() else {
            continue;
        };
        if !name.starts_with('_')
            && !matches!(name, "set" | "alias" | "export" | "import" | "mod")
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            && !recipes.iter().any(|r| r == name)
        {
            recipes.push(name.to_string());
        }
    }
    recipes
}

/// Walk upward from `start` to find the nearest directory containing tasks.
pub fn discover_upward(start: &Path) -> (std::path::PathBuf, Vec<Task>) {
    let mut cur = start;
    loop {
        let found = discover(cur);
        if !found.is_empty() {
            return (cur.to_path_buf(), found);
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => return (start.to_path_buf(), Vec::new()),
        }
    }
}

pub fn run(args: TasksArgs) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let (root, tasks) = discover_upward(&cwd);
    if tasks.is_empty() {
        bail!(
            "no tasks found in {} or parents (checked package.json, Makefile, justfile, Cargo.toml)",
            cwd.display()
        );
    }
    if args.list {
        for t in &tasks {
            println!("{:<6}  {:<18}  {}", t.source, t.name, t.command);
        }
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    for t in &tasks {
        let cmd_clean = t.command.replace(['\t', '\r', '\n'], " ");
        let name_clean = t.name.replace(['\t', '\r', '\n'], " ");
        let _ = tx.send(format!("{cmd_clean}\t[{}] {name_clean}", t.source));
    }
    drop(tx);
    let Some(cmd) = shellcraft_picker::interactive_stream_with_meta(
        rx,
        args.query.as_deref().unwrap_or(""),
        12,
        None,
        true,
        None,
    )?
    else {
        bail!("cancelled");
    };
    if args.run {
        #[cfg(windows)]
        let status = Command::new("cmd")
            .args(["/C", &cmd])
            .current_dir(&root)
            .status()?;
        #[cfg(not(windows))]
        let status = Command::new("sh")
            .args(["-c", &cmd])
            .current_dir(&root)
            .status()?;
        if !status.success() {
            std::process::exit(status.code().unwrap_or(1));
        }
    } else {
        println!("{cmd}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_package_json_makefile_and_justfile() {
        let pkg = r#"{
  "name": "demo",
  "scripts": {
    "dev": "vite",
    "build": "tsc && vite build",
    "test": "vitest"
  }
}"#;
        assert_eq!(
            parse_package_json_scripts(pkg),
            vec!["dev", "build", "test"]
        );

        let mk = ".PHONY: all clean\nCC := gcc\nall: build\nbuild:\n\techo hi\n_internal:\n\ttrue\nclean:\n\trm -rf dist\n";
        assert_eq!(parse_makefile(mk), vec!["all", "build", "clean"]);

        let jf = "set shell := [\"sh\", \"-cu\"]\n\n# run tests\ntest *args:\n  cargo test {{args}}\n_helper:\n  echo ok\nfmt:\n  cargo fmt\n";
        assert_eq!(parse_justfile(jf), vec!["test", "fmt"]);
    }
}
