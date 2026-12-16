//! `shellcraft alias`: list, add or remove shell aliases in `shellcraft.toml` and re-apply.

use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use shellcraft_core::Config;

#[derive(Subcommand)]
pub enum AliasCmd {
    /// List configured aliases
    List,
    /// Add or update an alias and re-apply
    Add {
        name: String,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Remove an alias and re-apply
    Remove { name: String },
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn format_key(name: &str) -> String {
    if name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        name.to_string()
    } else {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

fn format_value(val: &str) -> String {
    let escaped = val
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

fn is_aliases_header(line: &str) -> bool {
    let t = line.trim();
    t.strip_prefix('[')
        .and_then(|r| r.split_once(']'))
        .is_some_and(|(inner, after)| {
            let a = after.trim();
            inner.trim() == "aliases" && (a.is_empty() || a.starts_with('#'))
        })
}

fn unquote_toml_key(k: &str) -> &str {
    let t = k.trim();
    if let Some(s) = t.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        s
    } else if let Some(s) = t.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        s
    } else {
        t
    }
}

/// Set `name = "value"` inside `[aliases]` of `text`, preserving all other sections and comments.
fn set_alias_text(text: &str, name: &str, value: &str) -> String {
    let entry = format!("{} = {}", format_key(name), format_value(value));
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if let Some(h) = lines.iter().position(|l| is_aliases_header(l)) {
        let end = lines[h + 1..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(lines.len(), |i| h + 1 + i);
        let key_match = |l: &String| {
            l.split_once('=')
                .is_some_and(|(k, _)| unquote_toml_key(k) == name)
        };
        match lines[h + 1..end].iter().position(key_match) {
            Some(i) => lines[h + 1 + i] = entry,
            None => lines.insert(end, entry),
        }
    } else {
        if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
            lines.push(String::new());
        }
        lines.push("[aliases]".to_string());
        lines.push(entry);
    }
    lines.join("\n") + "\n"
}

/// Remove `name` from `[aliases]` of `text`; returns `None` if it was not present.
fn remove_alias_text(text: &str, name: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let h = lines.iter().position(|l| is_aliases_header(l))?;
    let end = lines[h + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| h + 1 + i);
    let idx = lines[h + 1..end].iter().position(|l| {
        l.split_once('=')
            .is_some_and(|(k, _)| unquote_toml_key(k) == name)
    })?;
    lines.remove(h + 1 + idx);
    Some(lines.join("\n") + "\n")
}

pub fn run(config_path: &Path, cmd: Option<AliasCmd>) -> Result<()> {
    let text = fs::read_to_string(config_path).with_context(|| {
        format!(
            "reading {} (run `shellcraft init` first)",
            config_path.display()
        )
    })?;
    match cmd.unwrap_or(AliasCmd::List) {
        AliasCmd::List => {
            let local = fs::read_to_string(Config::local_override_path(config_path)).ok();
            let cfg = Config::from_toml_with_overlay(&text, local.as_deref())?;
            if cfg.aliases.is_empty() {
                println!("no aliases configured (`shellcraft alias add <name> <command>`)");
                return Ok(());
            }
            for (k, v) in &cfg.aliases {
                println!("{k:<12} = {v}");
            }
            Ok(())
        }
        AliasCmd::Add { name, command } => {
            if !valid_name(&name) {
                bail!("invalid alias name `{name}`");
            }
            let value = command.join(" ");
            let updated = set_alias_text(&text, &name, &value);
            Config::from_toml(&updated).context("updated config is invalid")?;
            fs::write(config_path, updated)?;
            println!("alias {name} = {value}");
            crate::setup::apply::run(config_path, None, false, false)
        }
        AliasCmd::Remove { name } => {
            let Some(updated) = remove_alias_text(&text, &name) else {
                bail!("alias `{name}` is not configured");
            };
            Config::from_toml(&updated).context("updated config is invalid")?;
            fs::write(config_path, updated)?;
            println!("removed alias {name}");
            crate::setup::apply::run(config_path, None, false, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_updates_and_removes_aliases() {
        let base = "[shell]\nhistory_size = 100\n";
        let added = set_alias_text(base, "gs", "git status -sb");
        assert!(Config::from_toml(&added).is_ok());
        assert_eq!(
            Config::from_toml(&added)
                .unwrap()
                .aliases
                .get("gs")
                .map(String::as_str),
            Some("git status -sb")
        );
        let updated = set_alias_text(&added, "gs", "git status");
        assert_eq!(updated.matches("gs =").count(), 1);
        let removed = remove_alias_text(&updated, "gs").expect("removed");
        assert!(Config::from_toml(&removed).unwrap().aliases.is_empty());
        assert!(remove_alias_text(&removed, "gs").is_none());

        // dotted alias keys and special whitespace stay valid TOML
        let dotted = set_alias_text(base, "..", "cd ..");
        assert_eq!(
            Config::from_toml(&dotted)
                .unwrap()
                .aliases
                .get("..")
                .map(String::as_str),
            Some("cd ..")
        );
        let multiline = set_alias_text(base, "ml", "echo a\necho b");
        assert_eq!(
            Config::from_toml(&multiline)
                .unwrap()
                .aliases
                .get("ml")
                .map(String::as_str),
            Some("echo a\necho b")
        );
    }
}
