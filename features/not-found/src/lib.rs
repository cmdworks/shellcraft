//! `shellcraft suggest`: closest command names in PATH (used by command-not-found and `fix`).

use std::collections::BTreeSet;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use anyhow::{bail, Result};

/// Edit distance where swapping two neighbouring letters costs 1 (the common typo).
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, x) in d[0].iter_mut().enumerate() {
        *x = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let sub = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + sub);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// Up to `max` executable names within edit distance `len/3` (at least 1), closest first.
pub fn closest(word: &str, path: &str, max: usize) -> Vec<String> {
    // One or two letters are within one edit of far too many commands to be a useful guess.
    if word.chars().count() < 3 {
        return Vec::new();
    }
    let limit = (word.chars().count() / 3).max(1);
    let mut names = BTreeSet::new();
    for dir in std::env::split_paths(path).filter(|d| !d.as_os_str().is_empty()) {
        let Ok(rd) = fs::read_dir(dir) else {
            continue;
        };
        for e in rd.flatten() {
            let executable = fs::metadata(e.path()).is_ok_and(|m| {
                #[cfg(unix)]
                {
                    m.is_file() && m.permissions().mode() & 0o111 != 0
                }
                #[cfg(not(unix))]
                {
                    m.is_file()
                }
            });
            if let (true, Some(n)) = (executable, e.file_name().to_str()) {
                names.insert(n.to_string());
            }
        }
    }
    let mut hits: Vec<(usize, String)> = names
        .into_iter()
        .map(|n| (distance(word, &n), n))
        .filter(|(d, n)| *d > 0 && *d <= limit && n != word && n.chars().count() >= 2)
        .collect();
    hits.sort();
    hits.into_iter().take(max).map(|(_, n)| n).collect()
}

/// Common git subcommands for deterministic typo recovery (`git stauts` -> `git status`).
const GIT_SUBCOMMANDS: &[&str] = &[
    "add",
    "bisect",
    "branch",
    "checkout",
    "cherry-pick",
    "clone",
    "commit",
    "diff",
    "fetch",
    "grep",
    "init",
    "log",
    "merge",
    "mv",
    "pull",
    "push",
    "rebase",
    "remote",
    "reset",
    "restore",
    "revert",
    "rm",
    "show",
    "stash",
    "status",
    "switch",
    "tag",
    "worktree",
];

/// Split `s` into `(first_word, rest_including_leading_space)` without disturbing quotes or spacing.
fn split_first_word(s: &str) -> (&str, &str) {
    match s.find(char::is_whitespace) {
        Some(idx) => (&s[..idx], &s[idx..]),
        None => (s, ""),
    }
}

/// Deterministically suggest a fixed command for a failed invocation (zero network, <2 ms).
pub fn suggest_fix(cmd: &str, exit: i32, path: &str, git_branch: Option<&str>) -> Option<String> {
    suggest_fix_with_rules(cmd, exit, path, git_branch, &[])
}

/// Like [`suggest_fix`], checking user-defined `(when, replace, optional_exit)` rules first.
pub fn suggest_fix_with_rules(
    cmd: &str,
    exit: i32,
    path: &str,
    git_branch: Option<&str>,
    rules: &[(&str, &str, Option<i32>)],
) -> Option<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    for &(when, replace, want_exit) in rules {
        if !when.is_empty()
            && !replace.is_empty()
            && want_exit.map_or(true, |e| e == exit)
            && trimmed.contains(when)
        {
            return Some(trimmed.replacen(when, replace, 1));
        }
    }
    let (first, rest) = split_first_word(trimmed);

    // Permission denied -> prepend sudo (unless already sudo)
    if exit == 126 && first != "sudo" {
        return Some(format!("sudo {trimmed}"));
    }

    // `git push` without upstream -> `git push --set-upstream origin <branch>`
    if first == "git" {
        let after_git = rest.trim_start();
        let (sub, after_sub) = split_first_word(after_git);
        if sub == "push" && after_sub.trim().is_empty() {
            if let Some(b) = git_branch.filter(|b| !b.is_empty()) {
                return Some(format!("git push --set-upstream origin {b}"));
            }
        }
        // `git <typo>` -> closest known git subcommand (preserving all remaining args/quotes)
        if !sub.is_empty() && !sub.starts_with('-') && !GIT_SUBCOMMANDS.contains(&sub) {
            let limit = (sub.chars().count() / 3).max(1);
            if let Some(&best) = GIT_SUBCOMMANDS
                .iter()
                .min_by_key(|&&cand| distance(sub, cand))
                .filter(|&&cand| distance(sub, cand) <= limit)
            {
                return Some(format!("git {best}{after_sub}"));
            }
        }
    }

    // `cd <missing>` -> `mkdir -p <dir> && cd <dir>` for a single safe non-tilde path
    if first == "cd" {
        let target = rest.trim();
        let safe_target = !target.is_empty()
            && !target.starts_with('-')
            && !target.starts_with('~')
            && !target.contains(char::is_whitespace)
            && !target.contains([';', '&', '|', '`', '$', '(', ')', '<', '>', '\'', '"']);
        if safe_target && !std::path::Path::new(target).exists() {
            return Some(format!("mkdir -p {target} && cd {target}"));
        }
    }

    // Command not found (or first word not in PATH) -> closest executable in PATH
    if exit == 127 || !path_has(first, path) {
        if let Some(replacement) = closest(first, path, 1).into_iter().next() {
            return Some(format!("{replacement}{rest}"));
        }
    }
    None
}

fn path_has(cmd: &str, path: &str) -> bool {
    if cmd.contains('/') {
        return std::path::Path::new(cmd).is_file();
    }
    std::env::split_paths(path).any(|d| d.join(cmd).is_file())
}

/// Plain mode prints one name per line; `pretty` prints the whole "not found" message to stderr.
/// Arguments of `shellcraft suggest`.
#[derive(clap::Args)]
pub struct SuggestArgs {
    pub word: String,
    /// Print the whole styled "command not found" message to stderr
    #[arg(long)]
    pub pretty: bool,
}

pub fn run(args: SuggestArgs) -> Result<()> {
    let SuggestArgs { word, pretty } = args;
    let word = word.as_str();
    use std::io::IsTerminal;
    let path = std::env::var("PATH").unwrap_or_default();
    let hits = closest(word, &path, 3);
    if !pretty {
        if hits.is_empty() {
            bail!("no suggestion");
        }
        for h in hits {
            println!("{h}");
        }
        return Ok(());
    }
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let (red, bold, dim, green, off) = if color {
        ("\x1b[31m", "\x1b[1m", "\x1b[2m", "\x1b[32m", "\x1b[0m")
    } else {
        ("", "", "", "", "")
    };
    eprintln!("{red}\u{2717}{off} command not found: {bold}{word}{off}");
    if !hits.is_empty() {
        let names: Vec<String> = hits.iter().map(|h| format!("{green}{h}{off}")).collect();
        eprintln!(
            "  {dim}did you mean{off} {}  {dim}\u{b7} type{off} fix {dim}to retype it{off}",
            names.join(&format!("{dim},{off} "))
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn edit_distance() {
        assert_eq!(distance("gti", "git"), 1);
        assert_eq!(distance("git", "git"), 0);
        assert_eq!(distance("", "ab"), 2);
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("ab", ""), 2);
    }

    #[test]
    fn finds_close_executables_only() {
        let dir = std::env::temp_dir().join(format!("sc-suggest-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("mkdir");
        for (name, mode) in [
            ("git", 0o755),
            ("gist", 0o755),
            ("grep", 0o755),
            ("gitx", 0o644),
        ] {
            let f = dir.join(name);
            File::create(&f).expect("create");
            fs::set_permissions(&f, fs::Permissions::from_mode(mode)).expect("chmod");
        }
        let p = dir.to_str().expect("utf8");
        assert_eq!(
            closest("gti", p, 3),
            vec!["git"; 1],
            "gist is distance 3, gitx not executable"
        );
        assert_eq!(closest("gitt", p, 3), vec!["gist", "git"]);
        assert!(closest("zzzzzz", p, 3).is_empty());
        assert!(closest("git", p, 3).iter().all(|n| n != "git"));
        assert!(
            closest("gi", p, 3).is_empty(),
            "two letters are too short to guess"
        );
        assert!(closest("\u{e7}", p, 3).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn suggest_fix_handles_common_failures() {
        assert_eq!(
            suggest_fix("apt update", 126, "", None).as_deref(),
            Some("sudo apt update")
        );
        assert_eq!(
            suggest_fix("git push", 128, "", Some("feat/env")).as_deref(),
            Some("git push --set-upstream origin feat/env")
        );
        assert_eq!(
            suggest_fix("git stauts -s", 1, "", None).as_deref(),
            Some("git status -s")
        );
        assert_eq!(
            suggest_fix("git comit -m \"a  b\"", 1, "", None).as_deref(),
            Some("git commit -m \"a  b\"")
        );
        assert_eq!(suggest_fix("cd ~/somewhere", 1, "", None), None);
        assert_eq!(suggest_fix("cd foo;evil", 1, "", None), None);
        assert_eq!(
            suggest_fix("cd /nonexistent-sc-dir-xyz", 1, "", None).as_deref(),
            Some("mkdir -p /nonexistent-sc-dir-xyz && cd /nonexistent-sc-dir-xyz")
        );
        let dir = std::env::temp_dir().join(format!("sc-fix-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("mkdir");
        let git = dir.join("git");
        File::create(&git).expect("create");
        fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).expect("chmod");
        let p = dir.to_str().expect("utf8");
        assert_eq!(
            suggest_fix("gti status", 127, p, None).as_deref(),
            Some("git status")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
