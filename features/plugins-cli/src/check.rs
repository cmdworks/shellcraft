//! `plugin check`: validate a plugin directory and run its segments once.

use shellcraft_core::proc::wait_timeout;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use super::manage::read_manifest;

const MAX_PLUGIN_BYTES: u64 = 5 * 1024 * 1024;

/// Walk `dir` (skipping `.git`) to sum file sizes and scan text files for common security footguns.
fn hygiene_warnings(dir: &Path, m: &shellcraft_plugin::manifest::Manifest) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut total_bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(p);
                continue;
            }
            let Ok(md) = fs::symlink_metadata(&p) else {
                continue;
            };
            total_bytes += md.len();
            if md.len() > 256 * 1024 {
                continue;
            }
            let Ok(text) = fs::read_to_string(&p) else {
                continue;
            };
            let rel = p.strip_prefix(dir).unwrap_or(&p).display();
            let lower = text.to_ascii_lowercase();
            if (lower.contains("curl ") || lower.contains("wget "))
                && (lower.contains("| sh")
                    || lower.contains("| bash")
                    || lower.contains("| zsh")
                    || lower.contains("eval \"$("))
            {
                warnings.push(format!("{rel}: pipes a download directly into a shell"));
            }
            if !m.permissions.network
                && (lower.contains("curl ") || lower.contains("wget ") || lower.contains("http://"))
            {
                warnings.push(format!(
                    "{rel}: calls curl/wget/http without `[permissions] network = true`"
                ));
            }
        }
    }
    if total_bytes > MAX_PLUGIN_BYTES {
        warnings.push(format!(
            "plugin folder is {:.1} MB (keep plugins small)",
            total_bytes as f64 / (1024.0 * 1024.0)
        ));
    }
    warnings
}

/// Print a security and capability summary for every installed plugin.
pub(super) fn audit(config_path: &Path) -> Result<()> {
    let (data, lock_file) = super::manage::dirs(config_path)?;
    let lock = shellcraft_plugin::store::Lock::load(&lock_file);
    let (found, problems) = shellcraft_plugin::store::installed(&data, &lock);
    if found.is_empty() && problems.is_empty() {
        println!("no plugins installed");
        return Ok(());
    }
    println!(
        "{:<14} {:<8} {:<10} {:<18} capabilities",
        "plugin", "version", "trust", "permissions"
    );
    for p in found {
        let m = &p.manifest;
        let trust = match &p.trust {
            Ok(()) if lock.get(&m.name).is_some_and(|e| e.dev) => "linked",
            Ok(()) => "hash-ok",
            Err(_) => "UNTRUSTED",
        };
        let mut perms = Vec::new();
        if m.permissions.network {
            perms.push("net".to_string());
        }
        if !m.permissions.exec.is_empty() {
            perms.push(format!("exec({})", m.permissions.exec.len()));
        }
        if !m.permissions.write.is_empty() {
            perms.push(format!("write({})", m.permissions.write.len()));
        }
        let perm_str = if perms.is_empty() {
            "none".to_string()
        } else {
            perms.join(",")
        };
        let mut caps = Vec::new();
        if !m.segment.is_empty() {
            caps.push(format!("segments:{}", m.segment.len()));
        }
        if !m.command.is_empty() {
            caps.push(format!("cmds:{}", m.command.len()));
        }
        if !m.hook.is_empty() {
            caps.push(format!("hooks:{}", m.hook.len()));
        }
        if !m.snippets.is_empty() || !m.slot.is_empty() {
            caps.push(format!("shell:{}", m.snippets.len() + m.slot.len()));
        }
        if !m.binary.is_empty() {
            caps.push(format!("bins:{}", m.binary.len()));
        }
        if !m.theme.is_empty() {
            caps.push(format!("themes:{}", m.theme.len()));
        }
        let cap_str = if caps.is_empty() {
            "-".to_string()
        } else {
            caps.join(" ")
        };
        println!(
            "{:<14} {:<8} {:<10} {:<18} {cap_str}",
            m.name, m.version, trust, perm_str
        );
    }
    for pr in problems {
        println!("  warn  {pr}");
    }
    Ok(())
}

pub(super) fn check(path: &Path) -> Result<()> {
    let path = &path
        .canonicalize()
        .with_context(|| format!("{} not found", path.display()))?;
    let m = read_manifest(path)?;
    let mut failed = 0;
    let mut report = |ok: bool, text: String| {
        println!("{} {text}", if ok { "  ok  " } else { " FAIL " });
        if !ok {
            failed += 1;
        }
    };
    report(true, format!("manifest {} {}", m.name, m.version));
    if m.description.is_empty() {
        println!(" note   description is empty");
    }
    for (shell, file) in &m.snippets {
        let full = path.join(file);
        if !full.is_file() {
            report(false, format!("snippet {shell}: {file} is missing"));
            continue;
        }
        let tool = match shell.as_str() {
            "zsh" => Some(("zsh", vec!["-n"])),
            "bash" => Some(("bash", vec!["-n"])),
            "fish" => Some(("fish", vec!["-n"])),
            _ => None,
        };
        match tool.and_then(|(bin, args)| Command::new(bin).args(args).arg(&full).stdin(Stdio::null()).output().ok()) {
            Some(out) if out.status.success() => report(true, format!("snippet {shell}: syntax ok")),
            Some(out) => report(false, format!("snippet {shell}: {}", String::from_utf8_lossy(&out.stderr).trim())),
            None => println!(" note   snippet {shell}: syntax not checked (shell not installed or not checkable)"),
        }
    }
    let executables = m
        .command
        .iter()
        .map(|(n, c)| (format!("command {n}"), &c.run))
        .chain(
            m.hook
                .iter()
                .map(|(i, h)| (format!("hook {i} ({})", h.event), &h.run)),
        );
    for (label, run) in executables {
        if run.starts_with('@') {
            // a prebuilt binary: fetched and checksummed at install, not part of the folder
            println!(" note   {label}: {run} is a prebuilt binary (checked when installed)");
            continue;
        }
        let f = path.join(run);
        let ok = fs::metadata(&f).is_ok_and(|md| {
            #[cfg(unix)]
            {
                md.is_file()
                    && std::os::unix::fs::PermissionsExt::mode(&md.permissions()) & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                md.is_file()
            }
        });
        report(
            ok,
            format!(
                "{label}: {run} {}",
                if ok {
                    "is executable"
                } else {
                    "is missing or not executable"
                }
            ),
        );
    }
    for (id, seg) in &m.segment {
        if seg.command.starts_with('@') {
            println!(
                " note   segment {id}: {} is a prebuilt binary (checked when installed)",
                seg.command
            );
            continue;
        }
        let exe = path.join(&seg.command);
        if !exe.is_file() {
            report(false, format!("segment {id}: {} is missing", seg.command));
            continue;
        }
        let start = Instant::now();
        let child = Command::new(&exe)
            .current_dir(path)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut child) = child else {
            report(
                false,
                format!(
                    "segment {id}: cannot run {} (is it executable?)",
                    seg.command
                ),
            );
            continue;
        };
        let stdout = child.stdout.take();
        let reader = std::thread::spawn(move || -> String {
            let Some(mut so) = stdout else {
                return String::new();
            };
            use std::io::Read as _;
            let mut buf = Vec::new();
            let _ = (&mut so).take(64 * 1024).read_to_end(&mut buf);
            let _ = std::io::copy(&mut so, &mut std::io::sink());
            String::from_utf8_lossy(&buf).into_owned()
        });
        let status =
            match wait_timeout(&mut child, Duration::from_secs(2), Duration::from_millis(5))? {
                true => child.wait().ok(),
                false => None,
            };
        let ms = start.elapsed().as_millis();
        let out = if status.is_some() {
            reader.join().unwrap_or_default()
        } else {
            String::new()
        };
        match status {
            None => report(false, format!("segment {id}: timed out after 2 s")),
            Some(s) if !s.success() => report(false, format!("segment {id}: exited with {s}")),
            Some(_) => {
                let line = out.lines().next().unwrap_or("").trim().to_string();
                let slow = if ms > 50 {
                    " (slow: prompts show the cached line while it refreshes)"
                } else {
                    ""
                };
                report(
                    true,
                    format!("segment {id}: {ms} ms, prints {:?}{slow}", line),
                );
            }
        }
    }
    for w in hygiene_warnings(path, &m) {
        println!(" warn   {w}");
    }
    if failed > 0 {
        bail!("{failed} problem(s)");
    }
    Ok(())
}
