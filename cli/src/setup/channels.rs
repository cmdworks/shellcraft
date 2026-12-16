//! Built-in fuzzy channels (`ssh`, `git-pick`, `kill`) and cross-platform clipboard (`copy`).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
use clap::{Args, ValueEnum};

// ---------------------------------------------------------------------------
// 1. `shellcraft ssh`: fuzzy SSH host picker from ~/.ssh/config (+ Includes)
// ---------------------------------------------------------------------------

#[derive(Args)]
pub struct SshArgs {
    /// Print `ssh <host>` instead of connecting
    #[arg(long)]
    pub print: bool,
    /// List parsed hosts without opening the picker
    #[arg(long)]
    pub list: bool,
    /// Initial filter query
    #[arg(long)]
    pub query: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshHost {
    pub alias: String,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<String>,
}

impl SshHost {
    pub fn summary(&self) -> String {
        let mut s = String::new();
        if let Some(u) = &self.user {
            s.push_str(u);
            s.push('@');
        }
        s.push_str(self.hostname.as_deref().unwrap_or(&self.alias));
        if let Some(p) = &self.port {
            s.push(':');
            s.push_str(p);
        }
        s
    }
}

/// Parse an OpenSSH config file (and simple `Include` paths up to depth 4).
pub fn parse_ssh_config_file(path: &Path, depth: usize, out: &mut BTreeMap<String, SshHost>) {
    if depth > 4 {
        return;
    }
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let base_dir = path.parent().unwrap_or(Path::new("."));
    let mut current: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let Some(key) = parts.next() else {
            continue;
        };
        let val = parts
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('=')
            .trim();
        if val.is_empty() {
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "include" => {
                for pat in val.split_whitespace() {
                    let expanded = if let Some(rest) = pat.strip_prefix("~/") {
                        home_dir().map_or_else(|| PathBuf::from(pat), |h| h.join(rest))
                    } else if Path::new(pat).is_absolute() {
                        PathBuf::from(pat)
                    } else {
                        base_dir.join(pat)
                    };
                    if expanded.is_file() {
                        parse_ssh_config_file(&expanded, depth + 1, out);
                    } else if let Some(parent) = expanded.parent() {
                        if let Some(fname) = expanded.file_name().and_then(|n| n.to_str()) {
                            if let Some((pre, suf)) = fname.split_once('*') {
                                if let Ok(rd) = fs::read_dir(parent) {
                                    for entry in rd.flatten() {
                                        let p = entry.path();
                                        if p.is_file() {
                                            if let Some(n) = p.file_name().and_then(|x| x.to_str())
                                            {
                                                if n.len() >= pre.len() + suf.len()
                                                    && n.starts_with(pre)
                                                    && n.ends_with(suf)
                                                {
                                                    parse_ssh_config_file(&p, depth + 1, out);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "match" => {
                current.clear();
            }
            "host" => {
                current.clear();
                for alias in val.split_whitespace() {
                    if !alias.contains(['*', '?', '!']) {
                        current.push(alias.to_string());
                        out.entry(alias.to_string()).or_insert_with(|| SshHost {
                            alias: alias.to_string(),
                            ..Default::default()
                        });
                    }
                }
            }
            "hostname" => {
                for a in &current {
                    if let Some(h) = out.get_mut(a) {
                        h.hostname.get_or_insert_with(|| val.to_string());
                    }
                }
            }
            "user" => {
                for a in &current {
                    if let Some(h) = out.get_mut(a) {
                        h.user.get_or_insert_with(|| val.to_string());
                    }
                }
            }
            "port" => {
                for a in &current {
                    if let Some(h) = out.get_mut(a) {
                        h.port.get_or_insert_with(|| val.to_string());
                    }
                }
            }
            _ => {}
        }
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn run_ssh(args: SshArgs) -> Result<()> {
    let Some(home) = home_dir() else {
        bail!("cannot locate home directory");
    };
    let mut map = BTreeMap::new();
    parse_ssh_config_file(&home.join(".ssh").join("config"), 0, &mut map);
    if map.is_empty() {
        bail!("no hosts found in ~/.ssh/config");
    }
    if args.list {
        for h in map.values() {
            println!("{:<20}  {}", h.alias, h.summary());
        }
        return Ok(());
    }
    let items: Vec<String> = map
        .values()
        .map(|h| format!("{:<20}  {}", h.alias, h.summary()))
        .collect();
    let Some(chosen) =
        shellcraft_picker::interactive(&items, args.query.as_deref().unwrap_or(""), 12)?
    else {
        bail!("cancelled");
    };
    let host = chosen.split_whitespace().next().unwrap_or("").trim();
    if args.print {
        println!("ssh {host}");
        return Ok(());
    }
    let status = Command::new("ssh").arg("--").arg(host).status()?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 2. `shellcraft git-pick`: fuzzy picker for git branches, commits, stashes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, ValueEnum)]
pub enum GitKind {
    Branches,
    Commits,
    Stashes,
}

#[derive(Args)]
pub struct GitPickArgs {
    /// What to pick: branches (default), commits, or stashes
    #[arg(value_enum, default_value_t = GitKind::Branches)]
    pub kind: GitKind,
    /// Print the chosen ref/branch instead of switching/applying
    #[arg(long)]
    pub print: bool,
    /// Initial filter query
    #[arg(long)]
    pub query: Option<String>,
}

pub fn run_git_pick(args: GitPickArgs) -> Result<()> {
    let git_args: &[&str] = match args.kind {
        GitKind::Branches => &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)",
            "refs/heads/",
            "refs/remotes/",
        ],
        GitKind::Commits => &["log", "--oneline", "-n", "200"],
        GitKind::Stashes => &["stash", "list"],
    };
    let out = Command::new("git")
        .args(git_args)
        .output()
        .context("running git")?;
    if !out.status.success() {
        bail!("not in a git repository");
    }
    let mut items: Vec<String> = Vec::new();
    for raw in String::from_utf8_lossy(&out.stdout).lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if matches!(args.kind, GitKind::Branches) {
            if line.ends_with("/HEAD") {
                continue;
            }
            let normalized = line.strip_prefix("origin/").unwrap_or(line);
            if !items.iter().any(|x| x == normalized) {
                items.push(normalized.to_string());
            }
        } else {
            items.push(line.to_string());
        }
    }
    if items.is_empty() {
        bail!("no matching git entries found");
    }
    let Some(chosen) =
        shellcraft_picker::interactive(&items, args.query.as_deref().unwrap_or(""), 12)?
    else {
        bail!("cancelled");
    };
    match args.kind {
        GitKind::Branches => {
            let branch = chosen.trim();
            if args.print {
                println!("{branch}");
            } else {
                let st = Command::new("git").args(["switch", branch]).status()?;
                if !st.success() {
                    std::process::exit(st.code().unwrap_or(1));
                }
            }
        }
        GitKind::Commits => {
            let hash = chosen.split_whitespace().next().unwrap_or("").trim();
            println!("{hash}");
        }
        GitKind::Stashes => {
            let stash = chosen.split(':').next().unwrap_or("").trim();
            if args.print {
                println!("{stash}");
            } else {
                let st = Command::new("git")
                    .args(["stash", "apply", stash])
                    .status()?;
                if !st.success() {
                    std::process::exit(st.code().unwrap_or(1));
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 3. `shellcraft kill`: fuzzy process picker
// ---------------------------------------------------------------------------

#[derive(Args)]
pub struct KillArgs {
    /// Signal to send (default: TERM)
    #[arg(short = 's', long, default_value = "TERM")]
    pub signal: String,
    /// Print `kill -s <SIG> <PID>` instead of sending the signal
    #[arg(long)]
    pub print: bool,
    /// Initial filter query
    #[arg(long)]
    pub query: Option<String>,
}

pub fn run_kill(args: KillArgs) -> Result<()> {
    #[cfg(not(unix))]
    {
        let _ = args;
        bail!("`shellcraft kill` requires Unix `ps`/`kill`");
    }
    #[cfg(unix)]
    {
        let out = Command::new("ps")
            .args(["-eo", "pid=,pcpu=,pmem=,comm=,args="])
            .output()
            .context("running ps")?;
        let my_pid = std::process::id().to_string();
        let items: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && l.split_whitespace().next() != Some(my_pid.as_str()))
            .map(str::to_string)
            .collect();
        if items.is_empty() {
            bail!("no processes found");
        }
        let Some(chosen) =
            shellcraft_picker::interactive(&items, args.query.as_deref().unwrap_or(""), 12)?
        else {
            bail!("cancelled");
        };
        let Some(pid) = chosen.split_whitespace().next() else {
            bail!("could not parse PID");
        };
        if args.print {
            println!("kill -s {} {pid}", args.signal);
            return Ok(());
        }
        let st = Command::new("kill")
            .args(["-s", &args.signal, pid])
            .status()?;
        if !st.success() {
            bail!("kill failed for PID {pid}");
        }
        println!("sent {} to PID {pid}", args.signal);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 4. `shellcraft copy`: cross-platform clipboard + OSC 52 over SSH
// ---------------------------------------------------------------------------

#[derive(Args)]
pub struct CopyArgs {
    /// File whose contents to copy (omit to read stdin)
    pub file: Option<PathBuf>,
    /// Copy the current working directory path (`copypath`)
    #[arg(long)]
    pub pwd: bool,
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn pipe_to_cmd(cmd: &str, args: &[&str], data: &[u8]) -> bool {
    let Ok(mut child) = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(data);
    }
    child.wait().is_ok_and(|s| s.success())
}

pub fn run_copy(args: CopyArgs) -> Result<()> {
    let bytes = if args.pwd {
        std::env::var("PWD")
            .ok()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .into_bytes()
    } else if let Some(path) = args.file {
        fs::read(&path).with_context(|| format!("reading {}", path.display()))?
    } else {
        let mut buf = Vec::new();
        io::stdin().lock().read_to_end(&mut buf)?;
        buf
    };

    // Over SSH, emit OSC 52 so the local terminal emulator updates its clipboard.
    let over_ssh = std::env::var_os("SSH_CONNECTION").is_some();
    if !over_ssh {
        #[cfg(target_os = "macos")]
        if pipe_to_cmd("pbcopy", &[], &bytes) {
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        if pipe_to_cmd("wl-copy", &[], &bytes)
            || pipe_to_cmd("xclip", &["-selection", "clipboard"], &bytes)
            || pipe_to_cmd("xsel", &["--clipboard", "--input"], &bytes)
        {
            return Ok(());
        }
        #[cfg(windows)]
        if pipe_to_cmd("clip", &[], &bytes) {
            return Ok(());
        }
    }
    if bytes.len() > 74_994 {
        bail!(
            "OSC 52 clipboard payload too large ({} bytes; max 74994)",
            bytes.len()
        );
    }
    // OSC 52 fallback (works over SSH and in modern terminals like Ghostty/WezTerm/Kitty/iTerm2).
    let b64 = base64_encode(&bytes);
    print!("\x1b]52;c;{b64}\x07");
    io::stdout().flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_config_hosts_and_skips_wildcards() {
        let dir = std::env::temp_dir().join(format!("sc-ssh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config");
        fs::write(
            &cfg,
            "Host *\n  ServerAliveInterval 60\n\nHost prod-web\n  HostName 10.0.0.5\n  User deploy\n  Port 2222\n",
        )
        .unwrap();
        let mut map = BTreeMap::new();
        parse_ssh_config_file(&cfg, 0, &mut map);
        assert_eq!(map.len(), 1);
        let h = &map["prod-web"];
        assert_eq!(h.summary(), "deploy@10.0.0.5:2222");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_encodes_rfc4648() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
    }
}
