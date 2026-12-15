//! `shellcraft env`: trust-approved per-directory `.env` loader (`allow`, `deny`, `status`, `export`).
//!
//! A `.env` file is only exported after its exact canonical path and SHA-256 content hash have been
//! approved via `shellcraft env allow`. Any edit to the file invalidates the approval until the
//! user reviews and re-allows it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use sha2::{Digest, Sha256};
use shellcraft_core::paths;
use shellcraft_shell::{quote_for, ShellKind};

/// Environment variable names that can hijack dynamic loading or shell execution and are never
/// exported from `.env`.
const BLOCKED_KEYS: &[&str] = &[
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "LD_AUDIT",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
    "DYLD_FRAMEWORK_PATH",
    "IFS",
    "BASH_ENV",
    "ENV",
    "ZDOTDIR",
    "SHELLOPTS",
    "BASHOPTS",
    "PS4",
];

#[derive(Subcommand)]
pub enum EnvCmd {
    /// Trust a `.env` file (defaults to `./.env`) by recording its SHA-256
    Allow {
        /// Path to a `.env` file or directory containing `.env`
        path: Option<PathBuf>,
    },
    /// Revoke trust for a `.env` file (defaults to `./.env`)
    Deny {
        /// Path to a `.env` file or directory containing `.env`
        path: Option<PathBuf>,
    },
    /// Show whether a `.env` file is trusted, modified, or untrusted
    Status {
        /// Path to a `.env` file or directory containing `.env`
        path: Option<PathBuf>,
    },
    /// Emit shell export statements for an approved `.env` (prints nothing if unapproved)
    Export {
        /// Target shell: zsh, bash, fish, nu, pwsh
        #[arg(long, default_value = "zsh")]
        shell: String,
        /// Directory containing `.env` (defaults to current directory)
        dir: Option<PathBuf>,
    },
}

fn store_path() -> Result<PathBuf> {
    let dir =
        paths::data_dir(|k| std::env::var(k).ok()).context("cannot locate data dir: set HOME")?;
    Ok(dir.join("env-allow.tsv"))
}

fn load_allowlist(path: &Path) -> BTreeMap<String, String> {
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('\t')?;
            (!k.is_empty() && v.len() == 64).then(|| (k.to_string(), v.to_string()))
        })
        .collect()
}

fn save_allowlist(path: &Path, map: &BTreeMap<String, String>) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let mut out = String::new();
    for (k, v) in map {
        out.push_str(&format!("{k}\t{v}\n"));
    }
    fs::write(&tmp, out)?;
    shellcraft_core::proc::set_private_mode(&tmp);
    fs::rename(&tmp, path)?;
    Ok(())
}

fn resolve_env_file(path: Option<PathBuf>) -> Result<PathBuf> {
    let base = match path {
        Some(p) if p.is_dir() => p.join(".env"),
        Some(p) => p,
        None => std::env::current_dir()?.join(".env"),
    };
    Ok(base)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn valid_key(k: &str) -> bool {
    let mut chars = k.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn unquote_value(raw: &str) -> String {
    let v = raw.trim();
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].to_string();
    }
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut it = inner.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                match it.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    // Unquoted value: strip trailing `# comment` if preceded by whitespace.
    let mut prev_ws = false;
    for (idx, ch) in v.char_indices() {
        if ch == '#' && prev_ws {
            return v[..idx].trim_end().to_string();
        }
        prev_ws = ch.is_whitespace();
    }
    v.to_string()
}

/// Parse `.env` text into `(key, value)` pairs, skipping comments, invalid identifiers, and
/// dangerous loader/shell variables.
pub fn parse_dotenv(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed
            .strip_prefix("export")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .map_or(trimmed, str::trim_start);
        let Some((raw_key, raw_val)) = body.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if !valid_key(key) || BLOCKED_KEYS.iter().any(|b| b.eq_ignore_ascii_case(key)) {
            continue;
        }
        pairs.push((key.to_string(), unquote_value(raw_val)));
    }
    pairs
}

fn format_export(shell: ShellKind, key: &str, value: &str) -> String {
    let quoted = quote_for(shell, value);
    match shell {
        ShellKind::Zsh | ShellKind::Bash => format!("export {key}={quoted}"),
        ShellKind::Fish => format!("set -gx {key} {quoted}"),
        ShellKind::Nushell => format!("$env.{key} = {quoted}"),
        ShellKind::Pwsh => format!("$env:{key} = {quoted}"),
    }
}

pub fn run(cmd: EnvCmd) -> Result<()> {
    let store = store_path()?;
    match cmd {
        EnvCmd::Allow { path } => {
            let file = resolve_env_file(path)?;
            let canon = fs::canonicalize(&file)
                .with_context(|| format!("cannot find {}", file.display()))?;
            let bytes =
                fs::read(&canon).with_context(|| format!("cannot read {}", canon.display()))?;
            let hash = sha256_hex(&bytes);
            let mut map = load_allowlist(&store);
            map.insert(canon.to_string_lossy().into_owned(), hash.clone());
            save_allowlist(&store, &map)?;
            println!("allowed {} ({})", canon.display(), &hash[..12]);
            Ok(())
        }
        EnvCmd::Deny { path } => {
            let file = resolve_env_file(path)?;
            let key = fs::canonicalize(&file)
                .unwrap_or(file)
                .to_string_lossy()
                .into_owned();
            let mut map = load_allowlist(&store);
            if map.remove(&key).is_none() {
                println!("not in allowlist: {key}");
                return Ok(());
            }
            save_allowlist(&store, &map)?;
            println!("revoked {key}");
            Ok(())
        }
        EnvCmd::Status { path } => {
            let file = resolve_env_file(path)?;
            if !file.is_file() {
                println!("no .env at {}", file.display());
                return Ok(());
            }
            let canon = fs::canonicalize(&file)?;
            let key = canon.to_string_lossy();
            let bytes = fs::read(&canon)?;
            let hash = sha256_hex(&bytes);
            let map = load_allowlist(&store);
            match map.get(key.as_ref()) {
                Some(saved) if saved == &hash => {
                    println!("allowed: {} ({})", canon.display(), &hash[..12]);
                }
                Some(_) => {
                    println!(
                        "modified: {} (hash changed; run `shellcraft env allow` to re-approve)",
                        canon.display()
                    );
                }
                None => {
                    println!(
                        "untrusted: {} (run `shellcraft env allow` to trust)",
                        canon.display()
                    );
                }
            }
            Ok(())
        }
        EnvCmd::Export { shell, dir } => {
            let Some(kind) = ShellKind::parse(&shell) else {
                bail!("unknown shell `{shell}` (expected zsh, bash, fish, nu, or pwsh)");
            };
            let file = match dir {
                Some(d) => d.join(".env"),
                None => std::env::current_dir()?.join(".env"),
            };
            if !file.is_file() {
                return Ok(());
            }
            let canon = fs::canonicalize(&file)?;
            let bytes = fs::read(&canon)?;
            let hash = sha256_hex(&bytes);
            let map = load_allowlist(&store);
            match map.get(canon.to_string_lossy().as_ref()) {
                Some(saved) if saved == &hash => {
                    let text = String::from_utf8_lossy(&bytes);
                    for (k, v) in parse_dotenv(&text) {
                        println!("{}", format_export(kind, &k, &v));
                    }
                    Ok(())
                }
                Some(_) => {
                    eprintln!(
                        "shellcraft env: {} changed since allow (run `shellcraft env allow`)",
                        canon.display()
                    );
                    Ok(())
                }
                None => {
                    eprintln!(
                        "shellcraft env: {} is not allowed (run `shellcraft env allow`)",
                        canon.display()
                    );
                    Ok(())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotenv_and_blocks_dangerous_keys() {
        let input = r#"
# comment
APP_ENV=development
export API_URL="https://example.com/a\"b"
QUOTED='hello world'
TRAILING=foo # inline comment
LD_PRELOAD=/tmp/evil.so
DYLD_INSERT_LIBRARIES=/tmp/evil.dylib
123BAD=nope
IFS=:
"#;
        let pairs = parse_dotenv(input);
        assert_eq!(
            pairs,
            vec![
                ("APP_ENV".into(), "development".into()),
                ("API_URL".into(), "https://example.com/a\"b".into()),
                ("QUOTED".into(), "hello world".into()),
                ("TRAILING".into(), "foo".into()),
            ]
        );
    }

    #[test]
    fn format_export_quotes_per_shell() {
        assert_eq!(
            format_export(ShellKind::Zsh, "FOO", "a b"),
            "export FOO='a b'"
        );
        assert_eq!(
            format_export(ShellKind::Fish, "FOO", "a b"),
            "set -gx FOO 'a b'"
        );
    }
}
