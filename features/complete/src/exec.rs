//! Running `--help` safely: which programs may be run, and how.

use shellcraft_core::proc::wait_timeout;
use std::fs;
use std::io::Read as _;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const MAX_HELP_BYTES: usize = 128 * 1024;

/// Programs whose `--help` is never run: they can be destructive, are interactive, or start
/// something else.
pub(crate) const NEVER: &[&str] = &[
    "rm", "dd", "shred", "mkfs", "fdisk", "diskutil", "shutdown", "reboot", "halt", "poweroff",
    "init", "kill", "killall", "pkill", "sh", "bash", "zsh", "fish", "dash", "ksh", "csh", "tcsh",
    "nu", "pwsh", "python", "python3", "node", "ruby", "perl", "irb", "lua", "vi", "vim", "nvim",
    "emacs", "nano", "less", "more", "top", "htop", "ssh", "telnet", "nc", "sudo", "su", "doas",
    "login", "screen", "tmux",
];

/// Absolute path of `cmd` in `path`, if it is a plain executable in a directory only its owner
/// or root can write to.
pub fn resolve(cmd: &str, path: &str) -> Option<PathBuf> {
    if cmd.contains(['/', '\\']) || cmd.is_empty() {
        return None; // relative or explicit paths are never run
    }
    for dir in std::env::split_paths(path).filter(|d| d.is_absolute()) {
        let p = dir.join(cmd);
        let Ok(meta) = fs::metadata(&p) else { continue };
        #[cfg(unix)]
        {
            if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
                continue;
            }
            let dir_mode = fs::metadata(&dir).map_or(0o777, |m| m.permissions().mode());
            if dir_mode & 0o002 != 0 || meta.permissions().mode() & 0o002 != 0 {
                return None; // world-writable: anyone could have put it there
            }
        }
        #[cfg(not(unix))]
        if !meta.is_file() {
            continue;
        }
        return Some(p);
    }
    None
}

/// Output of `<exe> <args...> --help` (stdout and stderr, 1 s limit, no stdin, no pager).
pub(crate) fn run_help(exe: &Path, args: &[String], cwd: &Path) -> Option<String> {
    let mut child = Command::new(exe)
        .args(args)
        .arg("--help")
        // A neutral directory: project files (rust-toolchain, .tool-versions, ...) must not change
        // what a tool does for `--help`.
        .current_dir(cwd)
        .env("LC_ALL", "C")
        .env("TERM", "dumb")
        .env("PAGER", "cat")
        .env("MANPAGER", "cat")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let drain = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || -> String {
            let Some(mut p) = pipe else {
                return String::new();
            };
            let mut buf = Vec::new();
            let _ = (&mut p).take(MAX_HELP_BYTES as u64).read_to_end(&mut buf);
            let _ = std::io::copy(&mut p, &mut std::io::sink());
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let t_out = drain(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    );
    let t_err = drain(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    );
    let finished = wait_timeout(&mut child, Duration::from_secs(1), Duration::from_millis(5))
        .ok()
        .unwrap_or(false);
    if !finished {
        // Detach the pipe drain threads: if the killed process spawned a grandchild that inherited
        // stdout/stderr, joining here would block until the grandchild exits.
        return None;
    }
    let out_s = t_out.join().unwrap_or_default();
    let err_s = t_err.join().unwrap_or_default();
    Some(format!("{out_s}\n{err_s}\n"))
}
