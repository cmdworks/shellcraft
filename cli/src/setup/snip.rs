//! `shellcraft snip`: reusable command snippets (`add`, `list`, `remove`, `pick`).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use shellcraft_core::paths;

#[derive(Subcommand)]
pub enum SnipCmd {
    /// List saved snippets
    List,
    /// Save or update a snippet
    Add {
        name: String,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Remove a saved snippet
    Remove { name: String },
    /// Fuzzy-pick a snippet and print its command
    Pick {
        #[arg(long)]
        query: Option<String>,
    },
}

fn store_path() -> Result<PathBuf> {
    let dir =
        paths::data_dir(|k| std::env::var(k).ok()).context("cannot locate data dir: set HOME")?;
    Ok(dir.join("snippets.tsv"))
}

fn load(path: &std::path::Path) -> BTreeMap<String, String> {
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('\t')?;
            (!k.is_empty() && !v.is_empty()).then(|| (k.to_string(), v.to_string()))
        })
        .collect()
}

fn save(path: &std::path::Path, map: &BTreeMap<String, String>) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let mut out = String::new();
    for (k, v) in map {
        out.push_str(&format!("{k}\t{}\n", v.replace(['\t', '\r', '\n'], " ")));
    }
    fs::write(&tmp, out)?;
    shellcraft_core::proc::set_private_mode(&tmp);
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn run(cmd: Option<SnipCmd>) -> Result<()> {
    let file = store_path()?;
    let mut map = load(&file);
    match cmd.unwrap_or(SnipCmd::List) {
        SnipCmd::List => {
            if map.is_empty() {
                println!("no snippets saved (`shellcraft snip add <name> <command>`)");
                return Ok(());
            }
            for (k, v) in &map {
                println!("{k:<16}  {v}");
            }
            Ok(())
        }
        SnipCmd::Add { name, command } => {
            if name.is_empty() || name.contains(['\t', '\n', '\r']) {
                bail!("invalid snippet name `{name}`");
            }
            let body = command.join(" ");
            map.insert(name.clone(), body.clone());
            save(&file, &map)?;
            println!("saved snippet {name}: {body}");
            Ok(())
        }
        SnipCmd::Remove { name } => {
            if map.remove(&name).is_none() {
                bail!("snippet `{name}` does not exist");
            }
            save(&file, &map)?;
            println!("removed snippet {name}");
            Ok(())
        }
        SnipCmd::Pick { query } => {
            if map.is_empty() {
                bail!("no snippets saved (`shellcraft snip add <name> <command>`)");
            }
            let items: Vec<String> = map.iter().map(|(k, v)| format!("{k}\t{v}")).collect();
            let Some(chosen) =
                shellcraft_picker::interactive(&items, query.as_deref().unwrap_or(""), 12)?
            else {
                bail!("cancelled");
            };
            let cmd = chosen.split_once('\t').map_or(chosen.as_str(), |(_, v)| v);
            println!("{cmd}");
            Ok(())
        }
    }
}
