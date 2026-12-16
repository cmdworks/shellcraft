//! `shellcraft env`: direnv-style trust-approved per-directory environment loader
//! (`allow`, `deny`, `status`, `list`, `export`).
//!
//! By default searches for `.shellenv` (configurable via `[env_loader] files = [...]`), walking
//! upward from the current directory. A file is only exported after its exact canonical path and
//! SHA-256 content hash have been approved via `shellcraft env allow`. Any edit invalidates the
//! approval until re-allowed. Leaving a directory cleanly restores previous values and unsets
//! newly added keys.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use sha2::{Digest, Sha256};
use shellcraft_core::{cache, paths, Config};
use shellcraft_shell::{quote_for, ShellKind};

/// Environment variable names that can hijack dynamic loading or shell execution and are never
/// exported from env files.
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
    "_SC_ENV_FILE",
    "_SC_ENV_HASH",
    "_SC_ENV_DIFF",
];

const VAR_FILE: &str = "_SC_ENV_FILE";
const VAR_HASH: &str = "_SC_ENV_HASH";
const VAR_DIFF: &str = "_SC_ENV_DIFF";

#[derive(Subcommand)]
pub enum EnvCmd {
    /// Trust an env file (defaults to `./.shellenv` or first configured `[env_loader] files`)
    Allow {
        /// Path to an env file or directory containing one
        path: Option<PathBuf>,
    },
    /// Revoke trust for an env file
    Deny {
        /// Path to an env file or directory containing one
        path: Option<PathBuf>,
    },
    /// Show whether the current directory's env file is trusted, modified, or untrusted
    Status {
        /// Path to an env file or directory containing one
        path: Option<PathBuf>,
    },
    /// List all trusted env files and their current verification status
    List,
    /// Emit shell export/unset statements for enter/leave transitions
    Export {
        /// Target shell: zsh, bash, fish, nu, pwsh
        #[arg(long, default_value = "zsh")]
        shell: String,
        /// Directory to evaluate (defaults to current directory)
        dir: Option<PathBuf>,
    },
}

fn store_path() -> Result<PathBuf> {
    let dir =
        paths::data_dir(|k| std::env::var(k).ok()).context("cannot locate data dir: set HOME")?;
    Ok(dir.join("env-allow.tsv"))
}

fn safe_filename(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != ".."
}

fn configured_files(config_path: &Path) -> Vec<String> {
    let cached = paths::cache_dir(|k| std::env::var(k).ok())
        .and_then(|c| cache::load(&c.join("config.bin"), config_path));
    let cfg = cached
        .or_else(|| {
            let base = fs::read_to_string(config_path).ok()?;
            let local =
                fs::read_to_string(config_path.with_file_name("shellcraft.local.toml")).ok();
            Config::from_toml_with_overlay(&base, local.as_deref()).ok()
        })
        .unwrap_or_default();
    let files: Vec<String> = cfg
        .env_loader
        .files
        .into_iter()
        .filter(|f| safe_filename(f))
        .collect();
    if files.is_empty() {
        vec![".shellenv".to_string()]
    } else {
        files
    }
}

fn load_allowlist(path: &Path) -> BTreeMap<String, String> {
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('\t')?;
            (!k.is_empty() && v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| (k.to_string(), v.to_string()))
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

/// Walk upward from `start` for the first directory containing any filename in `files`.
fn find_env_file(start: &Path, files: &[String]) -> Option<PathBuf> {
    let mut cur = start;
    loop {
        for name in files {
            let cand = cur.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
        cur = cur.parent()?;
    }
}

fn resolve_target_file(path: Option<PathBuf>, files: &[String], walk_up: bool) -> Result<PathBuf> {
    let default_name = files.first().map_or(".shellenv", String::as_str);
    match path {
        Some(p) if p.is_dir() => {
            if walk_up {
                if let Some(found) = find_env_file(&p, files) {
                    return Ok(found);
                }
            } else {
                for name in files {
                    let cand = p.join(name);
                    if cand.is_file() {
                        return Ok(cand);
                    }
                }
            }
            Ok(p.join(default_name))
        }
        Some(p) => Ok(p),
        None => {
            let cwd = std::env::current_dir()?;
            if walk_up {
                if let Some(found) = find_env_file(&cwd, files) {
                    return Ok(found);
                }
            } else {
                for name in files {
                    let cand = cwd.join(name);
                    if cand.is_file() {
                        return Ok(cand);
                    }
                }
            }
            Ok(cwd.join(default_name))
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    encode_hex(&digest)
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn decode_hex(s: &str) -> Option<String> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    String::from_utf8(out).ok()
}

fn parse_diff(raw: &str) -> BTreeMap<String, Option<String>> {
    let mut map = BTreeMap::new();
    for entry in raw.split(';').filter(|s| !s.is_empty()) {
        if let Some(key) = entry.strip_prefix("U:") {
            if valid_key(key) {
                map.insert(key.to_string(), None);
            }
        } else if let Some(rest) = entry.strip_prefix("S:") {
            if let Some((key, hex)) = rest.split_once('=') {
                if valid_key(key) {
                    if let Some(val) = decode_hex(hex) {
                        map.insert(key.to_string(), Some(val));
                    }
                }
            }
        }
    }
    map
}

fn encode_diff(entries: &BTreeMap<String, Option<String>>) -> String {
    let mut parts = Vec::with_capacity(entries.len());
    for (k, v) in entries {
        match v {
            None => parts.push(format!("U:{k}")),
            Some(prev) => parts.push(format!("S:{k}={}", encode_hex(prev.as_bytes()))),
        }
    }
    parts.join(";")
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
    if let Some(after_open) = v.strip_prefix('\'') {
        if let Some(close) = after_open.find('\'') {
            let tail = after_open[close + 1..].trim();
            if tail.is_empty() || tail.starts_with('#') {
                return after_open[..close].to_string();
            }
        }
    }
    if let Some(after_open) = v.strip_prefix('"') {
        let mut out = String::with_capacity(after_open.len());
        let mut chars = after_open.char_indices();
        let mut closed_at = None;
        while let Some((idx, c)) = chars.next() {
            if c == '\\' {
                match chars.next().map(|(_, ch)| ch) {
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
            } else if c == '"' {
                closed_at = Some(idx);
                break;
            } else {
                out.push(c);
            }
        }
        if let Some(close) = closed_at {
            let tail = after_open[close + 1..].trim();
            if tail.is_empty() || tail.starts_with('#') {
                return out;
            }
        }
    }
    let mut prev_ws = false;
    for (idx, ch) in v.char_indices() {
        if ch == '#' && prev_ws {
            return v[..idx].trim_end().to_string();
        }
        prev_ws = ch.is_whitespace();
    }
    v.to_string()
}

#[cfg(test)]
pub fn parse_dotenv(text: &str) -> Vec<(String, String)> {
    parse_dotenv_full(text).0
}

/// Like [`parse_dotenv`], also returning any declarative `PATH_ADD=dir1:dir2` entries.
pub fn parse_dotenv_full(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut pairs = Vec::new();
    let mut path_adds = Vec::new();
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
        if key == "PATH_ADD" {
            let val = unquote_value(raw_val);
            let sep = if cfg!(windows) { ';' } else { ':' };
            for part in val.split(sep).map(str::trim).filter(|s| !s.is_empty()) {
                path_adds.push(part.to_string());
            }
            continue;
        }
        if !valid_key(key) || BLOCKED_KEYS.iter().any(|b| b.eq_ignore_ascii_case(key)) {
            continue;
        }
        pairs.push((key.to_string(), unquote_value(raw_val)));
    }
    (pairs, path_adds)
}

/// Resolve `PATH_ADD` entries relative to `base_dir` and prepend them to `current_path`.
fn build_added_path(base_dir: &Path, adds: &[String], current_path: &str) -> Option<String> {
    let sep = if cfg!(windows) { ';' } else { ':' };
    let mut prefix: Vec<String> = Vec::new();
    for raw in adds {
        let p = Path::new(raw);
        let full = if p.is_absolute() {
            p.to_path_buf()
        } else {
            base_dir.join(p)
        };
        let s = fs::canonicalize(&full)
            .unwrap_or(full)
            .to_string_lossy()
            .into_owned();
        if !prefix.contains(&s) {
            prefix.push(s);
        }
    }
    if prefix.is_empty() {
        return None;
    }
    let mut parts = prefix;
    for existing in current_path.split(sep).filter(|s| !s.is_empty()) {
        if !parts.iter().any(|p| p == existing) {
            parts.push(existing.to_string());
        }
    }
    Some(parts.join(&sep.to_string()))
}

fn format_export(shell: ShellKind, key: &str, value: &str) -> String {
    let quoted = quote_for(shell, value);
    match shell {
        ShellKind::Zsh | ShellKind::Bash => format!("export {key}={quoted}"),
        ShellKind::Fish => format!("set -gx {key} {quoted}"),
        ShellKind::Nushell if key == "PATH" => {
            format!("$env.PATH = ({quoted} | split row (char esep))")
        }
        ShellKind::Nushell => format!("$env.{key} = {quoted}"),
        ShellKind::Pwsh => format!("$env:{key} = {quoted}"),
    }
}

fn format_unset(shell: ShellKind, key: &str) -> String {
    match shell {
        ShellKind::Zsh | ShellKind::Bash => format!("unset {key}"),
        ShellKind::Fish => format!("set -e {key}"),
        ShellKind::Nushell => format!("hide-env -i {key}"),
        ShellKind::Pwsh => format!("Remove-Item Env:{key} -ErrorAction SilentlyContinue"),
    }
}

fn emit_unload(
    shell: ShellKind,
    prev_diff: &BTreeMap<String, Option<String>>,
    skip: &BTreeSet<String>,
    clear_meta: bool,
) {
    for (k, prev) in prev_diff {
        if skip.contains(k) {
            continue;
        }
        match prev {
            None => println!("{}", format_unset(shell, k)),
            Some(v) => println!("{}", format_export(shell, k, v)),
        }
    }
    if clear_meta {
        println!("{}", format_unset(shell, VAR_FILE));
        println!("{}", format_unset(shell, VAR_HASH));
        println!("{}", format_unset(shell, VAR_DIFF));
    }
}

pub fn run(config_path: &Path, cmd: EnvCmd) -> Result<()> {
    let store = store_path()?;
    let files = configured_files(config_path);
    match cmd {
        EnvCmd::Allow { path } => {
            let file = resolve_target_file(path, &files, false)?;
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
            let file = resolve_target_file(path, &files, false)?;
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
            let file = resolve_target_file(path, &files, true)?;
            if !file.is_file() {
                println!("no env file found (searched: {})", files.join(", "));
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
        EnvCmd::List => {
            let map = load_allowlist(&store);
            if map.is_empty() {
                println!("no trusted env files (`shellcraft env allow`)");
                return Ok(());
            }
            for (path, saved_hash) in &map {
                let p = Path::new(path);
                let state = match fs::read(p) {
                    Err(_) => "missing",
                    Ok(bytes) if sha256_hex(&bytes) == *saved_hash => "allowed",
                    Ok(_) => "modified",
                };
                println!("{state:<9} {path}  ({})", &saved_hash[..12]);
            }
            Ok(())
        }
        EnvCmd::Export { shell, dir } => {
            let Some(kind) = ShellKind::parse(&shell) else {
                bail!("unknown shell `{shell}` (expected zsh, bash, fish, nu, or pwsh)");
            };
            let base_raw = match dir {
                Some(d) => d,
                None => std::env::current_dir()?,
            };
            let base = fs::canonicalize(&base_raw).unwrap_or(base_raw);
            let prev_file = std::env::var(VAR_FILE).unwrap_or_default();
            let prev_hash = std::env::var(VAR_HASH).unwrap_or_default();
            let prev_diff = parse_diff(&std::env::var(VAR_DIFF).unwrap_or_default());
            let allowlist = load_allowlist(&store);

            let Some(found) = find_env_file(&base, &files) else {
                if !prev_file.is_empty() {
                    emit_unload(kind, &prev_diff, &BTreeSet::new(), true);
                }
                return Ok(());
            };
            let canon = fs::canonicalize(&found)?;
            let canon_str = canon.to_string_lossy().into_owned();
            let bytes = fs::read(&canon)?;
            let hash = sha256_hex(&bytes);

            // Fast no-op when already loaded with the exact same file & hash and still trusted.
            if prev_file == canon_str
                && prev_hash == hash
                && allowlist.get(&canon_str).is_some_and(|h| h == &hash)
            {
                return Ok(());
            }

            match allowlist.get(&canon_str) {
                Some(saved) if saved == &hash => {
                    let text = String::from_utf8_lossy(&bytes);
                    let (mut pairs, path_adds) = parse_dotenv_full(&text);
                    if !path_adds.is_empty() {
                        let base_dir = canon.parent().unwrap_or(Path::new("."));
                        let baseline_path = prev_diff
                            .get("PATH")
                            .and_then(|o| o.clone())
                            .or_else(|| std::env::var("PATH").ok())
                            .unwrap_or_default();
                        if let Some(next_path) =
                            build_added_path(base_dir, &path_adds, &baseline_path)
                        {
                            pairs.push(("PATH".to_string(), next_path));
                        }
                    }
                    let new_keys: BTreeSet<String> = pairs.iter().map(|(k, _)| k.clone()).collect();
                    if !prev_file.is_empty() {
                        emit_unload(kind, &prev_diff, &new_keys, false);
                    }
                    let mut next_diff = BTreeMap::new();
                    for (k, v) in &pairs {
                        let baseline = if let Some(prev) = prev_diff.get(k) {
                            prev.clone()
                        } else {
                            std::env::var(k).ok()
                        };
                        next_diff.entry(k.clone()).or_insert(baseline);
                        println!("{}", format_export(kind, k, v));
                    }
                    println!("{}", format_export(kind, VAR_FILE, &canon_str));
                    println!("{}", format_export(kind, VAR_HASH, &hash));
                    println!(
                        "{}",
                        format_export(kind, VAR_DIFF, &encode_diff(&next_diff))
                    );
                    Ok(())
                }
                Some(_) => {
                    if !prev_file.is_empty() {
                        emit_unload(kind, &prev_diff, &BTreeSet::new(), true);
                    }
                    eprintln!(
                        "shellcraft env: {} changed since allow (run `shellcraft env allow`)",
                        canon.display()
                    );
                    Ok(())
                }
                None => {
                    if !prev_file.is_empty() {
                        emit_unload(kind, &prev_diff, &BTreeSet::new(), true);
                    }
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
_SC_ENV_DIFF=tamper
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
    fn diff_round_trips_unset_and_restored_values() {
        let mut diff = BTreeMap::new();
        diff.insert("NEW_VAR".to_string(), None);
        diff.insert("OLD_VAR".to_string(), Some("a;b=c\nline2".to_string()));
        let encoded = encode_diff(&diff);
        assert_eq!(parse_diff(&encoded), diff);
    }

    #[test]
    fn format_export_and_unset_per_shell() {
        assert_eq!(
            format_export(ShellKind::Zsh, "FOO", "a b"),
            "export FOO='a b'"
        );
        assert_eq!(format_unset(ShellKind::Zsh, "FOO"), "unset FOO");
        assert_eq!(
            format_export(ShellKind::Fish, "FOO", "a b"),
            "set -gx FOO 'a b'"
        );
        assert_eq!(format_unset(ShellKind::Fish, "FOO"), "set -e FOO");
    }

    #[test]
    fn rejects_path_traversal_filenames() {
        assert!(safe_filename(".shellenv"));
        assert!(safe_filename(".env"));
        assert!(!safe_filename("../evil"));
        assert!(!safe_filename("a/b"));
        assert!(!safe_filename(".."));
        assert!(!safe_filename(""));
    }
}
