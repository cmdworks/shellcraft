//! Outside plugins: any executable that prints one line becomes a prompt segment.
//!
//! Configure it as `[plugin.<name>] segment = "/path/to/exe"` and list `<name>` in
//! `[prompt] segments`. The executable prints a single line, optionally starting with a tone in
//! brackets (`[warn] 3 todos`; tones: git, version, tool, warn, dim; default `tool`). Empty output
//! shows nothing.
//!
//! The prompt never runs it. It shows the last output cached for the current directory, and when
//! that is older than `ttl_ms` it starts `shellcraft plugin refresh segment <name> <dir>` in the
//! background, which runs the executable (2 s limit) and stores the line.

use shellcraft_core::proc::wait_timeout;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{Ctx, Segment, Tone};

const MAX_CACHED_DIRS: usize = 64;
const RETRY_MS: u64 = 3_000;

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn cache_file(dir: &Path, name: &str) -> PathBuf {
    dir.join("segments").join(format!("{name}.tsv"))
}

/// Parse `[tone] text` (or plain text) into a segment, stripping raw terminal escapes.
pub fn parse_line(line: &str) -> Option<Segment> {
    let clean = shellcraft_core::proc::strip_escapes(line);
    let line = clean.trim();
    if line.is_empty() {
        return None;
    }
    if let Some(rest) = line.strip_prefix('[') {
        if let Some((tone, text)) = rest.split_once(']') {
            let tone = match tone.trim() {
                "git" => Some(Tone::Git),
                "version" => Some(Tone::Version),
                "tool" => Some(Tone::Tool),
                "warn" => Some(Tone::Warn),
                "dim" => Some(Tone::Dim),
                "ok" => Some(Tone::Ok),
                "err" => Some(Tone::Err),
                _ => None,
            };
            if let (Some(tone), text) = (tone, text.trim()) {
                return (!text.is_empty()).then(|| Segment::new(text, tone));
            }
        }
    }
    Some(Segment::new(line, Tone::Tool))
}

type CacheRows = Vec<(u128, String, String)>;

fn load_rows(file: &Path) -> CacheRows {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            let ts: u128 = f.next()?.parse().ok()?;
            let dir = f.next()?.to_string();
            let line = f.next().unwrap_or("").to_string();
            (!dir.is_empty()).then_some((ts, dir, line))
        })
        .collect()
}

fn store_rows(file: &Path, rows: &CacheRows) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    let mut out = String::new();
    for (ts, dir, line) in rows.iter().take(MAX_CACHED_DIRS) {
        out.push_str(&format!("{ts}\t{dir}\t{line}\n"));
    }
    fs::write(&tmp, out)?;
    shellcraft_core::proc::set_private_mode(&tmp);
    fs::rename(&tmp, file)
}

fn upsert_row(rows: &mut CacheRows, cwd: &Path, ts: u128, line: String) {
    let key = cwd.to_string_lossy();
    if key.contains(['\t', '\r', '\n']) {
        return;
    }
    rows.retain(|(_, d, _)| d != key.as_ref());
    rows.insert(
        0,
        (ts, key.into_owned(), line.replace(['\t', '\r', '\n'], " ")),
    );
    rows.truncate(MAX_CACHED_DIRS);
}

/// Segment for plugin `name`, from cache; starts a background refresh when it is stale.
pub fn segments(name: &str, ttl_ms: u64, ctx: &Ctx) -> Vec<Segment> {
    let Some(dir) = ctx.cache_dir else {
        return Vec::new();
    };
    let file = cache_file(dir, name);
    let mut rows = load_rows(&file);
    let cwd_str = ctx.cwd.to_string_lossy();
    let now = now_ms();
    let cached = rows
        .iter()
        .find(|(_, d, _)| d == cwd_str.as_ref())
        .map(|(ts, _, line)| (line.clone(), now.saturating_sub(*ts) >= u128::from(ttl_ms)));
    let needs_refresh = cached.as_ref().map_or(true, |(_, stale)| *stale);
    if needs_refresh && (ctx.env)("SHELLCRAFT_NO_BG").is_none() {
        // Mark an in-flight retry window before spawning so rapid prompts do not burst-spawn
        // duplicate refreshes while preserving the last known text for this directory.
        let window = u128::from(RETRY_MS.min(ttl_ms.max(250)));
        let retry_ts = now
            .saturating_sub(u128::from(ttl_ms))
            .saturating_add(window);
        let prev = cached.as_ref().map_or_else(String::new, |(l, _)| l.clone());
        upsert_row(&mut rows, ctx.cwd, retry_ts, prev);
        let _ = store_rows(&file, &rows);
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe)
                .args(["plugin", "refresh", "segment", name])
                .arg(ctx.cwd)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
    cached
        .and_then(|(line, _)| parse_line(&line))
        .into_iter()
        .collect()
}

/// Segment of an installed plugin (a row of the baked list): hidden unless one of its `when`
/// files exists in the project, otherwise cached and refreshed like any outside segment.
pub fn baked_segments(row: &crate::store::Baked, ctx: &Ctx) -> Vec<Segment> {
    if !row.when.is_empty()
        && !ctx
            .cwd
            .ancestors()
            .take(8)
            .any(|d| row.when.iter().any(|f| d.join(f).exists()))
    {
        return Vec::new();
    }
    segments(&format!("{}.{}", row.plugin, row.id), row.ttl_ms, ctx)
}

/// Name of the OS-native sandbox wrapper available on this machine, if any.
pub fn sandbox_backend() -> Option<&'static str> {
    #[cfg(target_os = "macos")]
    {
        Path::new("/usr/bin/sandbox-exec")
            .is_file()
            .then_some("sandbox-exec")
    }
    #[cfg(target_os = "linux")]
    {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .any(|d| d.join("bwrap").is_file())
            .then_some("bwrap")
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// Build a `Command` for `command`, optionally wrapped in an OS-native read-only sandbox
/// (`sandbox-exec` on macOS, `bwrap` on Linux) that blocks network and sensitive home folders.
fn segment_command(command: &str, cwd: &Path, cache_dir: &Path, sandbox: bool) -> Command {
    if sandbox {
        #[cfg(target_os = "macos")]
        if Path::new("/usr/bin/sandbox-exec").is_file() {
            let home = std::env::var("HOME").unwrap_or_default();
            let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
            let canon_or_raw = |p: &Path| {
                fs::canonicalize(p).unwrap_or_else(|_| {
                    p.parent()
                        .and_then(|par| fs::canonicalize(par).ok())
                        .and_then(|cp| p.file_name().map(|n| cp.join(n)))
                        .unwrap_or_else(|| p.to_path_buf())
                })
            };
            let cache_canon = canon_or_raw(cache_dir);
            let mut profile =
                String::from("(version 1)\n(allow default)\n(deny network*)\n(deny file-write*)\n");
            profile.push_str(&format!(
                "(allow file-write* (subpath \"/tmp\") (subpath \"/private/tmp\") (subpath \"/dev\") (subpath \"{}\") (subpath \"{}\"))\n",
                esc(&cache_dir.display().to_string()),
                esc(&cache_canon.display().to_string())
            ));
            if !home.is_empty() {
                let home_canon = canon_or_raw(Path::new(&home));
                for secret in [".ssh", ".aws", ".gnupg", ".kube"] {
                    let raw_p = esc(&format!("{home}/{secret}"));
                    let can_p = esc(&home_canon.join(secret).display().to_string());
                    profile.push_str(&format!(
                        "(deny file-read* (subpath \"{raw_p}\") (subpath \"{can_p}\"))\n"
                    ));
                }
            }
            let mut c = Command::new("/usr/bin/sandbox-exec");
            c.args(["-p", &profile, command]).current_dir(cwd);
            return c;
        }
        #[cfg(target_os = "linux")]
        if sandbox_backend() == Some("bwrap") {
            let mut c = Command::new("bwrap");
            c.args([
                "--unshare-net",
                "--ro-bind",
                "/",
                "/",
                "--dev",
                "/dev",
                "--proc",
                "/proc",
                "--tmpfs",
                "/tmp",
            ]);
            if let Ok(home) = std::env::var("HOME") {
                for secret in [".ssh", ".aws", ".gnupg", ".kube"] {
                    let p = PathBuf::from(&home).join(secret);
                    if p.is_dir() {
                        c.arg("--tmpfs").arg(p);
                    }
                }
            }
            c.arg("--").arg(command).current_dir(cwd);
            return c;
        }
        let _ = cache_dir;
    }
    let mut c = Command::new(command);
    c.current_dir(cwd);
    c
}

/// Run an arbitrary command interactively inside an OS-native sandbox (`sandbox-exec` on macOS,
/// `bwrap` on Linux): read-only rootfs, optional network (`allow_net`), optional writable `rw_dirs`,
/// and `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube` hidden. Returns the child's exit status code.
pub fn run_sandboxed(
    cmd: &[String],
    cwd: &Path,
    allow_net: bool,
    rw_dirs: &[PathBuf],
) -> std::io::Result<i32> {
    let Some((prog, args)) = cmd.split_first() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "missing command to run",
        ));
    };
    #[cfg(target_os = "macos")]
    {
        if !Path::new("/usr/bin/sandbox-exec").is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "macOS sandbox-exec not found",
            ));
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let canon_or_raw = |p: &Path| {
            fs::canonicalize(p).unwrap_or_else(|_| {
                p.parent()
                    .and_then(|par| fs::canonicalize(par).ok())
                    .and_then(|cp| p.file_name().map(|n| cp.join(n)))
                    .unwrap_or_else(|| p.to_path_buf())
            })
        };
        let mut profile = String::from("(version 1)\n(allow default)\n");
        if !allow_net {
            profile.push_str("(deny network*)\n");
        }
        profile.push_str("(deny file-write*)\n");
        profile.push_str(
            "(allow file-write* (subpath \"/tmp\") (subpath \"/private/tmp\") (subpath \"/dev\")",
        );
        for d in rw_dirs {
            let abs = if d.is_absolute() {
                d.clone()
            } else {
                cwd.join(d)
            };
            let can = canon_or_raw(&abs);
            profile.push_str(&format!(
                " (subpath \"{}\") (subpath \"{}\")",
                esc(&abs.display().to_string()),
                esc(&can.display().to_string())
            ));
        }
        profile.push_str(")\n");
        if !home.is_empty() {
            let home_canon = canon_or_raw(Path::new(&home));
            for secret in [".ssh", ".aws", ".gnupg", ".kube"] {
                let raw_p = esc(&format!("{home}/{secret}"));
                let can_p = esc(&home_canon.join(secret).display().to_string());
                profile.push_str(&format!(
                    "(deny file-read* file-write* (subpath \"{raw_p}\") (subpath \"{can_p}\"))\n"
                ));
            }
        }
        let status = Command::new("/usr/bin/sandbox-exec")
            .args(["-p", &profile, prog])
            .args(args)
            .current_dir(cwd)
            .status()?;
        Ok(status.code().unwrap_or(1))
    }
    #[cfg(target_os = "linux")]
    {
        if sandbox_backend() != Some("bwrap") {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "bubblewrap (`bwrap`) not found on PATH",
            ));
        }
        let mut c = Command::new("bwrap");
        if !allow_net {
            c.arg("--unshare-net");
        }
        c.args([
            "--ro-bind",
            "/",
            "/",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
        ]);
        for d in rw_dirs {
            let abs = if d.is_absolute() {
                d.clone()
            } else {
                cwd.join(d)
            };
            let p = fs::canonicalize(&abs).unwrap_or(abs);
            c.arg("--bind").arg(&p).arg(&p);
        }
        if let Ok(home) = std::env::var("HOME") {
            for secret in [".ssh", ".aws", ".gnupg", ".kube"] {
                let p = PathBuf::from(&home).join(secret);
                if p.is_dir() {
                    c.arg("--tmpfs").arg(p);
                }
            }
        }
        let status = c.arg("--").arg(prog).args(args).current_dir(cwd).status()?;
        Ok(status.code().unwrap_or(1))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (prog, args, cwd, allow_net, rw_dirs);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "sandboxing requires macOS (sandbox-exec) or Linux (bwrap)",
        ))
    }
}

/// Run `command` in `cwd` (2 s limit) and store its first output line for the prompt.
pub fn refresh(name: &str, command: &str, cwd: &Path, cache_dir: &Path) -> std::io::Result<()> {
    let sandbox = std::env::var_os("SHELLCRAFT_SANDBOX").is_some_and(|v| !v.is_empty() && v != "0");
    refresh_with_sandbox(name, command, cwd, cache_dir, sandbox)
}

/// Like [`refresh`], explicitly controlling OS-native read-only sandboxing.
pub fn refresh_with_sandbox(
    name: &str,
    command: &str,
    cwd: &Path,
    cache_dir: &Path,
    sandbox: bool,
) -> std::io::Result<()> {
    let mut child = segment_command(command, cwd, cache_dir, sandbox)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take();
    // Drain stdout concurrently so a verbose executable (>64 KB) cannot block on a full OS pipe.
    let reader = std::thread::spawn(move || -> String {
        let Some(so) = stdout else {
            return String::new();
        };
        use std::io::{BufRead, BufReader, Read};
        let mut br = BufReader::new(so);
        let mut first = String::new();
        let _ = (&mut br).take(4096).read_line(&mut first);
        let _ = std::io::copy(&mut br, &mut std::io::sink());
        first.lines().next().unwrap_or("").to_string()
    });
    let finished = wait_timeout(
        &mut child,
        Duration::from_secs(2),
        Duration::from_millis(10),
    )?;
    let line = if finished {
        reader.join().unwrap_or_default()
    } else {
        // Detach reader thread: a grandchild may still hold stdout open after the child is killed.
        String::new()
    };
    let file = cache_file(cache_dir, name);
    let mut rows = load_rows(&file);
    upsert_row(&mut rows, cwd, now_ms(), line);
    store_rows(&file, &rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn parses_tone_prefix() {
        assert_eq!(
            parse_line("[warn] 3 todos"),
            Some(Segment::new("3 todos", Tone::Warn))
        );
        assert_eq!(parse_line("plain"), Some(Segment::new("plain", Tone::Tool)));
        assert_eq!(
            parse_line("[unknown] x"),
            Some(Segment::new("[unknown] x", Tone::Tool))
        );
        assert_eq!(parse_line("   "), None);
        assert_eq!(parse_line("[dim]"), None);
    }

    #[test]
    fn refresh_then_read_from_cache() {
        let root = std::env::temp_dir().join(format!("sc-ext-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("mkdir");
        let exe = root.join("seg");
        fs::write(
            &exe,
            "#!/bin/sh\necho \"[version] hello from $(basename \"$PWD\")\"\n",
        )
        .expect("write");
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).expect("chmod");
        let cache = root.join("cache");
        refresh("demo", exe.to_str().expect("utf8"), &root, &cache).expect("refresh");
        let env = |k: &str| (k == "SHELLCRAFT_NO_BG").then(|| "1".to_string());
        let none = |_: &str| None;
        let ctx = Ctx {
            cwd: &root,
            home: None,
            cache_dir: Some(&cache),
            env: &env,
            opt: &none,
        };
        let segs = segments("demo", 60_000, &ctx);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].parts[0].1, Tone::Version);
        assert!(segs[0].parts[0].0.starts_with("hello from sc-ext-"));
        // another directory does not reuse the cached line, and refreshing there keeps both
        let dir_b = root.join("dir_b");
        fs::create_dir_all(&dir_b).expect("mkdir b");
        let other = Ctx {
            cwd: &dir_b,
            home: None,
            cache_dir: Some(&cache),
            env: &env,
            opt: &none,
        };
        assert!(segments("demo", 60_000, &other).is_empty());
        refresh("demo", exe.to_str().expect("utf8"), &dir_b, &cache).expect("refresh b");
        assert!(segments("demo", 60_000, &ctx)[0].parts[0]
            .0
            .starts_with("hello from sc-ext-"));
        assert_eq!(
            segments("demo", 60_000, &other)[0].parts[0].0,
            "hello from dir_b"
        );
        // large stdout (>128 KB) does not deadlock on the OS pipe buffer
        let noisy = root.join("noisy");
        fs::write(
            &noisy,
            "#!/bin/sh\necho '[ok] first-line'\nawk 'BEGIN{for(i=0;i<20000;i++)print \"1234567890\"}'\n",
        )
        .expect("write noisy");
        fs::set_permissions(&noisy, fs::Permissions::from_mode(0o755)).expect("chmod");
        refresh("noisy", noisy.to_str().expect("utf8"), &root, &cache).expect("refresh noisy");
        assert_eq!(
            segments("noisy", 60_000, &ctx),
            vec![Segment::new("first-line", Tone::Ok)]
        );
        // a missing executable is an error, not a panic
        assert!(refresh("bad", "/no/such/exe", &root, &cache).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sandbox_refresh_runs_clean_segment() {
        let root = std::env::temp_dir().join(format!("sc-ext-sb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("mkdir");
        let exe = root.join("seg");
        fs::write(&exe, "#!/bin/sh\necho '[ok] sandboxed'\n").expect("write");
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).expect("chmod");
        let cache = root.join("cache");
        refresh_with_sandbox("sb", exe.to_str().expect("utf8"), &root, &cache, true)
            .expect("sandboxed refresh");
        let env = |k: &str| (k == "SHELLCRAFT_NO_BG").then(|| "1".to_string());
        let none = |_: &str| None;
        let ctx = Ctx {
            cwd: &root,
            home: None,
            cache_dir: Some(&cache),
            env: &env,
            opt: &none,
        };
        assert_eq!(
            segments("sb", 60_000, &ctx),
            vec![Segment::new("sandboxed", Tone::Ok)]
        );
        #[cfg(target_os = "macos")]
        assert_eq!(sandbox_backend(), Some("sandbox-exec"));
        let _ = fs::remove_dir_all(&root);
    }
}
