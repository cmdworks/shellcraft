//! `shellcraft hist`: command history with exit status, duration and directory.

use shellcraft_core::proc::now_secs as now;
use std::path::PathBuf;

use crate::db::{Db, Query, Record};
use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use shellcraft_core::paths;

#[derive(Args)]
pub struct Filter {
    /// Words that must all appear in the command
    pub terms: Vec<String>,
    /// Only commands run in the current directory
    #[arg(long)]
    pub here: bool,
    /// Only commands that succeeded
    #[arg(long)]
    pub ok: bool,
    /// Maximum results (0 = all)
    #[arg(short = 'n', long, default_value_t = 0)]
    pub limit: usize,
    /// Keep repeated commands instead of showing each once
    #[arg(long)]
    pub all: bool,
    /// Append exit status, duration and directory metadata after a tab
    #[arg(long)]
    pub with_meta: bool,
}

#[derive(Subcommand)]
pub enum HistCmd {
    /// Record a command (called by the shell after each command)
    Add {
        #[arg(long, default_value_t = 0)]
        exit: i32,
        /// Duration in milliseconds
        #[arg(long, default_value_t = 0)]
        duration: u64,
        #[arg(long)]
        cwd: Option<String>,
        /// Which shell session wrote this (its pid): other sessions use it to notice that a
        /// command came from somewhere else
        #[arg(long)]
        session: Option<String>,
        /// The command line
        #[arg(trailing_var_arg = true, required = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Print matching commands, newest first (one per line, for fzf)
    Search(Filter),
    /// Like search, with time, exit status and directory
    List(Filter),
    /// Print the best completion of a typed prefix (used for the dim inline suggestion)
    Suggest {
        /// Prefer commands run in this directory
        #[arg(long)]
        cwd: Option<String>,
        /// What has been typed so far
        #[arg(trailing_var_arg = true, required = true, allow_hyphen_values = true)]
        prefix: Vec<String>,
    },
    /// Recent successful commands as `directory<TAB>command`, newest first (the zsh line editor
    /// loads these once to suggest from memory)
    Recent {
        #[arg(short = 'n', long, default_value_t = 3000)]
        limit: usize,
    },
    /// Totals and the most used (or slowest / most-failed) commands
    Stats {
        /// Rank by longest recorded duration (milliseconds) instead of frequency
        #[arg(long)]
        slow: bool,
        /// Show only failed commands
        #[arg(long)]
        failed: bool,
        /// Scope statistics to the current directory
        #[arg(long)]
        here: bool,
    },
    /// Import existing history from ~/.zsh_history, ~/.bash_history, fish_history (or FILE)
    Import {
        /// Specific history file to import (default: standard zsh, bash and fish files)
        file: Option<PathBuf>,
        /// Force format: zsh, bash or fish
        #[arg(long)]
        shell: Option<String>,
    },
    /// Remove old, failed, excess or secret-matching history entries
    Prune {
        /// Keep at most the newest N commands
        #[arg(long)]
        keep: Option<usize>,
        /// Remove commands older than DAYS days
        #[arg(long)]
        older_than: Option<u64>,
        /// Remove all commands with a non-zero exit status
        #[arg(long)]
        failed: bool,
        /// Remove commands containing SUBSTR (case-insensitive)
        #[arg(long)]
        matching: Option<String>,
    },
    /// Remove existing commands that look like inline secrets or tokens
    Scrub,
}

fn file() -> Result<PathBuf> {
    let dir =
        paths::data_dir(|k| std::env::var(k).ok()).context("cannot locate data dir: set HOME")?;
    Ok(dir.join("history.db"))
}

/// Current directory matching what shell hooks record (`$PWD` first, then `current_dir()`).
fn current_cwd() -> Option<String> {
    std::env::var("PWD")
        .ok()
        .filter(|p| !p.is_empty())
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        })
}

fn run_query(f: &Filter, db: &Db) -> Result<Vec<Record>> {
    let cwd = f.here.then(current_cwd).flatten();
    db.search(&Query {
        terms: &f.terms,
        cwd: cwd.as_deref(),
        ok_only: f.ok,
        unique: !f.all,
        limit: f.limit,
    })
}

pub fn run(cmd: HistCmd) -> Result<()> {
    let path = file()?;
    match cmd {
        HistCmd::Add {
            exit,
            duration,
            cwd,
            session,
            command,
        } => {
            let command = command.join(" ");
            // Like HISTCONTROL=ignorespace: a leading space (or an obvious inline API token)
            // keeps a command out of history.
            if crate::import::should_skip(&command) {
                return Ok(());
            }
            let cwd = cwd.unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            Db::open(&path)
                .and_then(|db| {
                    db.add(&Record {
                        when: now(),
                        exit,
                        duration_ms: duration,
                        cwd,
                        command,
                    })
                })
                .with_context(|| format!("writing {}", path.display()))?;
            // tell other sessions (they read this one small file, no process) that history changed
            touch_stamp(&path, session.as_deref());
            Ok(())
        }
        HistCmd::Search(f) => {
            let db = Db::open(&path)?;
            for r in run_query(&f, &db)? {
                let cmd = r.command.replace('\n', " ");
                if f.with_meta {
                    println!("{cmd}\t[exit {} · {}ms · {}]", r.exit, r.duration_ms, r.cwd);
                } else {
                    println!("{cmd}");
                }
            }
            Ok(())
        }
        HistCmd::List(f) => {
            let db = Db::open(&path)?;
            for r in run_query(&f, &db)? {
                println!(
                    "{}  {:>3}  {:>6}ms  {}  {}",
                    r.when,
                    r.exit,
                    r.duration_ms,
                    r.cwd,
                    r.command.replace('\n', " ")
                );
            }
            Ok(())
        }
        HistCmd::Suggest { cwd, prefix } => {
            let db = Db::open(&path)?;
            // Keep the typed text exactly (the shell passes it as one word).
            let typed = prefix.join(" ");
            match db.suggest(&typed, cwd.as_deref())? {
                Some(s) => {
                    println!("{s}");
                    Ok(())
                }
                None => std::process::exit(1),
            }
        }
        HistCmd::Recent { limit } => {
            for (cwd, cmd) in Db::open(&path)?.recent(limit)? {
                println!("{cwd}\t{cmd}");
            }
            Ok(())
        }
        HistCmd::Stats { slow, failed, here } => {
            let cwd = here.then(current_cwd).flatten();
            let (total, failed_n, top) =
                Db::open(&path)?.stats_filtered(cwd.as_deref(), slow, failed)?;
            println!("commands: {total}  failed: {failed_n}");
            for (cmd, n) in top {
                if slow {
                    println!("{n:>6}ms  {}", cmd.replace('\n', " "));
                } else {
                    println!("{n:>6}  {}", cmd.replace('\n', " "));
                }
            }
            Ok(())
        }
        HistCmd::Import {
            file: target,
            shell,
        } => {
            let ts = now();
            let db = Db::open(&path)?;
            let mut total_added = 0usize;
            let parse_one = |kind: &str, bytes: &[u8]| match kind {
                "zsh" => crate::import::parse_zsh(bytes, ts),
                "fish" => crate::import::parse_fish(bytes, ts),
                _ => crate::import::parse_bash(bytes, ts),
            };
            match target {
                Some(f) => {
                    let bytes =
                        std::fs::read(&f).with_context(|| format!("reading {}", f.display()))?;
                    let kind = crate::import::detect_kind(shell.as_deref(), &f, &bytes);
                    total_added += db.import_batch(&parse_one(kind, &bytes))?;
                }
                None => {
                    let home = std::env::var_os("HOME").map(PathBuf::from);
                    let xdg = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
                    for (kind, src) in crate::import::default_sources(
                        home.as_deref(),
                        xdg.as_deref(),
                        shell.as_deref(),
                    ) {
                        if let Ok(bytes) = std::fs::read(&src) {
                            total_added += db.import_batch(&parse_one(kind, &bytes))?;
                        }
                    }
                }
            }
            if total_added > 0 {
                touch_stamp(&path, None);
            }
            println!("imported {total_added} commands");
            Ok(())
        }
        HistCmd::Prune {
            keep,
            older_than,
            failed,
            matching,
        } => {
            let cutoff = older_than.map(|d| now().saturating_sub(d.saturating_mul(86_400)));
            let removed = Db::open(&path)?.prune(keep, cutoff, failed, matching.as_deref())?;
            if removed > 0 {
                touch_stamp(&path, None);
            }
            println!("removed {removed} commands");
            Ok(())
        }
        HistCmd::Scrub => {
            let removed = Db::open(&path)?.scrub(crate::import::should_skip)?;
            if removed > 0 {
                touch_stamp(&path, None);
            }
            println!("scrubbed {removed} sensitive commands");
            Ok(())
        }
    }
}

fn touch_stamp(db_path: &std::path::Path, session: Option<&str>) {
    let stamp = format!(
        "{} {}\n",
        session.unwrap_or_default(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let stamp_path = db_path.with_file_name("history.stamp");
    let _ = std::fs::write(&stamp_path, stamp);
    shellcraft_core::proc::set_private_mode(&stamp_path);
}
