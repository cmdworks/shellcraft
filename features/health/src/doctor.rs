//! `shellcraft doctor`: report problems with the setup. Exits non-zero if any check fails.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Result};
use shellcraft_core::{paths, Config, Shell};
use shellcraft_shell::rc;

use shellcraft_shell::{env, pick_shell, rc_path};

struct Report {
    failed: u32,
}

impl Report {
    fn ok(&self, msg: &str) {
        println!("  ok    {msg}");
    }
    fn warn(&self, msg: &str) {
        println!("  warn  {msg}");
    }
    fn fail(&mut self, msg: &str) {
        self.failed += 1;
        println!("  FAIL  {msg}");
    }
}

fn on_path(bin: &str) -> Option<PathBuf> {
    let path = env("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(bin))
        .find(|p| p.is_file())
}

/// Arguments of `shellcraft doctor`.
#[derive(clap::Args)]
pub struct DoctorArgs {
    /// zsh, bash or fish (default: [shell] default, then $SHELL)
    #[arg(long)]
    pub shell: Option<String>,
    /// Repair missing config, stale init scripts/caches and missing rc wiring automatically
    #[arg(long)]
    pub fix: bool,
}

pub fn run(config_path: &Path, args: DoctorArgs) -> Result<()> {
    let shell = args.shell.as_deref();
    let fix = args.fix;
    let mut r = Report { failed: 0 };
    println!("shellcraft {} doctor", env!("CARGO_PKG_VERSION"));

    if fix && !config_path.exists() {
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(config_path, shellcraft_core::DEFAULT_CONFIG)?;
        println!("  fix   wrote default config to {}", config_path.display());
    }

    let local_path = Config::local_override_path(config_path);
    let local_text = fs::read_to_string(&local_path).ok();
    let cfg = match fs::read_to_string(config_path) {
        Ok(text) => match Config::from_toml_with_overlay(&text, local_text.as_deref()) {
            Ok(cfg) => {
                r.ok(&format!("config {} is valid", config_path.display()));
                if local_text.is_some() {
                    r.ok(&format!("local override {} merged", local_path.display()));
                }
                cfg
            }
            Err(e) => {
                r.fail(&format!("config {}: {e}", config_path.display()));
                bail!("doctor found 1 problem");
            }
        },
        Err(_) => {
            r.fail(&format!(
                "no config at {} (run `shellcraft init` or `shellcraft doctor --fix`)",
                config_path.display()
            ));
            bail!("doctor found 1 problem");
        }
    };

    for (name, on) in &cfg.tools {
        if !on {
            continue;
        }
        match on_path(name) {
            Some(p) => r.ok(&format!("tool {name}: {}", p.display())),
            None => r.warn(&format!(
                "tool {name} is enabled but not on PATH (skipped at shell start)"
            )),
        }
    }

    let shell = match pick_shell(shell, &cfg) {
        Ok(s) => s,
        Err(e) => {
            r.fail(&format!("{e}"));
            return finish(r);
        }
    };

    let mut cfg = cfg;
    let (expected, plugins) = shellcraft_shell::generate(&mut cfg, shell, config_path)?;
    let cache_dir = paths::cache_dir(env);
    let init = cache_dir
        .as_deref()
        .map(|d| d.join(format!("init.{}", shell.file_ext())));
    let mut needs_write = false;
    match init.as_deref().map(fs::read_to_string) {
        Some(Ok(actual)) if actual == expected => r.ok(&format!(
            "init script is up to date ({})",
            init.as_deref()
                .map_or_else(String::new, |p| p.display().to_string())
        )),
        Some(Ok(_)) if fix => {
            needs_write = true;
        }
        Some(Ok(_)) => r.fail("init script is stale (run `shellcraft apply` or `doctor --fix`)"),
        _ if fix => {
            needs_write = true;
        }
        _ => r.fail("init script missing (run `shellcraft apply` or `doctor --fix`)"),
    }
    if needs_write {
        if let (Some(dir), Some(init_path)) = (cache_dir.as_deref(), init.as_deref()) {
            fs::create_dir_all(dir)?;
            fs::write(init_path, &expected)?;
            let _ = shellcraft_plugin::store::bake(dir, &plugins);
            let _ = shellcraft_core::cache::store(&dir.join("config.bin"), config_path, &cfg);
            println!("  fix   regenerated {}", init_path.display());
        } else {
            r.fail("cannot locate cache dir to regenerate init script");
        }
    }

    match shell_syntax_check(shell, &expected) {
        Some(Ok(())) => r.ok(&format!(
            "{} accepts the generated script (-n)",
            shell.name()
        )),
        Some(Err(e)) => r.fail(&format!(
            "{} rejects the generated script: {e}",
            shell.name()
        )),
        None => r.warn(&format!("{} not found, syntax check skipped", shell.name())),
    }

    match rc_path(shell) {
        Ok(path) => match fs::read_to_string(&path) {
            Ok(t) if t.contains(rc::MARK_BEGIN) => r.ok(&format!("{} is wired", path.display())),
            existing if fix => {
                if let Some(init_path) = init.as_deref() {
                    let init_q =
                        shellcraft_shell::quote_for(shell, &init_path.display().to_string());
                    let line = match shell {
                        Shell::Fish => format!("test -r {init_q}; and source {init_q}"),
                        Shell::Nushell => format!("source {init_q}"),
                        Shell::Pwsh => format!("if (Test-Path {init_q}) {{ . {init_q} }}"),
                        _ => format!("[ -r {init_q} ] && . {init_q}"),
                    };
                    let prev = existing.unwrap_or_default();
                    let updated = rc::upsert(&prev, &line);
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&path, updated)?;
                    println!("  fix   wired {}", path.display());
                } else {
                    r.fail("cannot locate init script to wire rc file");
                }
            }
            _ => r.fail(&format!(
                "{} is not wired (run `shellcraft apply --rc` or `doctor --fix`)",
                path.display()
            )),
        },
        Err(e) => r.fail(&format!("{e}")),
    }

    // Security & integrity checks: owner-only permissions on private data files and plugin locks.
    if let Some(data_dir) = paths::data_dir(env) {
        #[cfg(unix)]
        for name in [
            "history.db",
            "env-allow.tsv",
            "pins.tsv",
            "snippets.tsv",
            "jump.tsv",
        ] {
            let p = data_dir.join(name);
            if let Ok(md) = fs::metadata(&p) {
                use std::os::unix::fs::PermissionsExt;
                let mode = md.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    if fix {
                        shellcraft_core::proc::set_private_mode(&p);
                        println!("  fix   tightened {} permissions to 0600", p.display());
                    } else {
                        r.warn(&format!(
                            "{} is readable by group/others ({mode:o}; run `doctor --fix`)",
                            p.display()
                        ));
                    }
                }
            }
        }
        let lock_file = config_path.with_file_name("shellcraft.lock");
        if lock_file.is_file() {
            let lock = shellcraft_plugin::store::Lock::load(&lock_file);
            let (found, problems) = shellcraft_plugin::store::installed(&data_dir, &lock);
            let untrusted: Vec<&str> = found
                .iter()
                .filter(|p| p.trust.is_err())
                .map(|p| p.manifest.name.as_str())
                .collect();
            if untrusted.is_empty() && problems.is_empty() {
                r.ok(&format!(
                    "plugins lock verified ({} installed)",
                    found.len()
                ));
            } else {
                for n in untrusted {
                    r.fail(&format!("plugin `{n}` failed hash verification"));
                }
                for p in problems {
                    r.warn(&format!("plugin: {p}"));
                }
            }
        }
    }
    if cfg.safety.sandbox_segments {
        match shellcraft_plugin::external::sandbox_backend() {
            Some(backend) => r.ok(&format!("segment sandbox active ({backend})")),
            None => r.warn("safety.sandbox_segments is enabled but no sandbox backend (sandbox-exec or bwrap) was found"),
        }
    }
    finish(r)
}

fn finish(r: Report) -> Result<()> {
    if r.failed > 0 {
        bail!("doctor found {} problem(s)", r.failed);
    }
    println!("all good");
    Ok(())
}

/// `None` if the shell binary is not installed.
fn shell_syntax_check(shell: Shell, script: &str) -> Option<Result<(), String>> {
    use std::io::Write as _;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp = std::env::temp_dir().join(format!(
        "shellcraft-doctor-{}-{nonce}.{}",
        std::process::id(),
        shell.file_ext()
    ));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).ok()?;
    if f.write_all(script.as_bytes()).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    drop(f);
    let out = match shell {
        Shell::Nushell => Command::new("nu")
            .args(["--ide-check", "10"])
            .arg(&tmp)
            .output(),
        Shell::Pwsh => {
            let escaped = tmp.display().to_string().replace('\'', "''");
            let ps = format!(
                "$e=$null; [void][System.Management.Automation.Language.Parser]::ParseFile('{escaped}', [ref]$null, [ref]$e); if ($e.Count -gt 0) {{ $e | ForEach-Object {{ $_.Message }}; exit 1 }}"
            );
            Command::new("pwsh")
                .args(["-NoProfile", "-Command", &ps])
                .output()
        }
        _ => Command::new(shell.name()).arg("-n").arg(&tmp).output(),
    };
    let _ = fs::remove_file(&tmp);
    match out {
        Err(_) => None,
        Ok(o) if o.status.success() => {
            if shell == Shell::Nushell {
                let stdout = String::from_utf8_lossy(&o.stdout);
                if stdout.contains("\"type\":\"diagnostic\"")
                    && stdout.contains("\"severity\":\"Error\"")
                {
                    return Some(Err(stdout.trim().to_string()));
                }
            }
            Some(Ok(()))
        }
        Ok(o) => Some(Err(String::from_utf8_lossy(&o.stderr).trim().to_string())),
    }
}
