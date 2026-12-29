//! Git plugin: branch, dirty/staged markers and repository state, read from `.git` without a `git`
//! subprocess.

mod object;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use object::{common_dir, head_tree_entries, resolve_head, HeadState, Oid};
use shellcraft_plugin::{Ctx, Plugin, Segment, Tone};

pub struct Git;

/// Tracked working-tree and staged index status of a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepoStatus {
    /// A tracked file in the working tree differs from `.git/index` (or has an unmerged stage).
    pub unstaged: bool,
    /// `.git/index` differs from `HEAD`'s commit tree.
    pub staged: bool,
}

impl RepoStatus {
    pub fn is_dirty(self) -> bool {
        self.unstaged || self.staged
    }
}

impl Plugin for Git {
    fn name(&self) -> &'static str {
        "git"
    }

    fn describe(&self) -> &'static str {
        "branch, dirty/staged marker and merge/rebase state, no git subprocess"
    }

    fn segments(&self, ctx: &Ctx) -> Vec<Segment> {
        let Some(branch) = git_branch(ctx.cwd) else {
            return Vec::new();
        };
        // options (`[plugin.git.options]`, or set by a theme): `prefix` before the branch, `dirty`,
        // optional `staged`, and `clean` markers (default: `*` when dirty or staged, nothing when clean)
        let opt = |k: &str, default: &str| (ctx.opt)(k).unwrap_or_else(|| default.to_string());
        let prefix = opt("prefix", "");
        let mut seg = Segment::new(format!("{prefix}{branch}"), Tone::Git);
        if let Some(state) = git_state(ctx.cwd) {
            seg = seg.push(format!("|{state}"), Tone::Warn);
        }
        let separate_staged = (ctx.opt)("staged").is_some_and(|s| !s.is_empty());
        let status = if separate_staged {
            git_status(ctx.cwd)
        } else {
            git_dirty(ctx.cwd).map(|d| RepoStatus {
                unstaged: d,
                staged: false,
            })
        };
        match status {
            Some(st) if st.is_dirty() => {
                let staged_opt = (ctx.opt)("staged").unwrap_or_default();
                if st.staged && !staged_opt.is_empty() {
                    seg = seg.push(staged_opt, Tone::Warn);
                }
                if st.unstaged || (st.staged && !separate_staged) {
                    let dirty = opt("dirty", "*");
                    if !dirty.is_empty() {
                        let tone = if (ctx.opt)("dirty").is_some() {
                            Tone::Err
                        } else {
                            Tone::Warn
                        };
                        seg = seg.push(dirty, tone);
                    }
                }
            }
            // opt-in (`untracked = "?"`): finding new files means walking the work tree
            Some(_) if !opt("untracked", "").is_empty() && git_untracked(ctx.cwd) => {
                seg = seg.push(opt("untracked", ""), Tone::Err);
            }
            Some(_) => {
                let clean = opt("clean", "");
                if !clean.is_empty() {
                    seg = seg.push(clean, Tone::Ok);
                }
            }
            None => {}
        }
        let stash_opt = (ctx.opt)("stash").unwrap_or_default();
        if !stash_opt.is_empty() {
            let n = git_stash_count(ctx.cwd);
            if n > 0 {
                seg = seg.push(format!(" {stash_opt}{n}"), Tone::Tool);
            }
        }
        vec![seg]
    }
}

/// Number of entries in `.git/logs/refs/stash` (0 if none or not in a repo), without spawning `git`.
pub fn git_stash_count(dir: &Path) -> usize {
    let Some((_, gitdir)) = find_repo(dir) else {
        return 0;
    };
    let common = common_dir(&gitdir);
    fs::read_to_string(common.join("logs/refs/stash"))
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0)
}

/// Work tree root and git dir of the repository containing `dir`.
pub fn find_repo(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    for d in dir.ancestors() {
        let dot = d.join(".git");
        if dot.is_dir() {
            return Some((d.to_path_buf(), dot));
        }
        if dot.is_file() {
            // worktree or submodule: `gitdir: <path>`
            let text = fs::read_to_string(&dot).ok()?;
            let p = Path::new(text.strip_prefix("gitdir:")?.trim());
            let gitdir = if p.is_absolute() {
                p.to_path_buf()
            } else {
                d.join(p)
            };
            return Some((d.to_path_buf(), gitdir));
        }
    }
    None
}

/// Branch name (or short hash when detached) of the repository containing `dir`.
pub fn git_branch(dir: &Path) -> Option<String> {
    let (_, gitdir) = find_repo(dir)?;
    let head = fs::read_to_string(gitdir.join("HEAD")).ok()?;
    let head = head.trim();
    Some(match head.strip_prefix("ref: refs/heads/") {
        Some(b) => b.to_string(),
        None => head.chars().take(7).collect(),
    })
}

/// Largest index scanned; bigger repositories get no marker rather than a slow prompt.
const MAX_INDEX_ENTRIES: usize = 20_000;

/// Working-tree and staged index status without a `git` subprocess (`DIRC` v2, v3 and v4; loose
/// and packed `HEAD` trees). `None` when it cannot tell (unsupported index version, huge repo, or
/// missing index). Untracked files are not scanned so `.gitignore` folders stay fast and accurate.
pub fn git_status(dir: &Path) -> Option<RepoStatus> {
    scan_repo(dir, false, None)
}

/// Whether a tracked file is modified in the working tree or staged in `.git/index`.
pub fn git_dirty(dir: &Path) -> Option<bool> {
    scan_repo(dir, true, None).map(RepoStatus::is_dirty)
}

/// Most work tree entries looked at for a new file; past this the answer is "none".
const MAX_WALK_ENTRIES: usize = 5_000;

/// Is there a file that is neither in the index nor ignored?
pub fn git_untracked(dir: &Path) -> bool {
    let Some((work, _)) = find_repo(dir) else {
        return false;
    };
    let mut tracked = HashSet::new();
    if scan_repo(dir, false, Some(&mut tracked)).is_none() {
        return false;
    }
    ignore::WalkBuilder::new(&work)
        .hidden(false)
        .filter_entry(|e| e.file_name() != ".git")
        .build()
        .flatten()
        .take(MAX_WALK_ENTRIES)
        .filter(|e| e.file_type().is_some_and(|t| !t.is_dir()))
        .any(|e| {
            e.path()
                .strip_prefix(&work)
                .ok()
                .and_then(Path::to_str)
                .is_some_and(|p| !tracked.contains(&p.replace('\\', "/")))
        })
}

fn meta_differs(m: &fs::Metadata, size: u32, mtime_s: u32, mtime_ns: u32) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        m.size() as u32 != size || m.mtime() as u32 != mtime_s || m.mtime_nsec() as u32 != mtime_ns
    }
    #[cfg(not(unix))]
    {
        let Ok(mod_t) = m.modified() else {
            return true;
        };
        let Ok(dur) = mod_t.duration_since(std::time::UNIX_EPOCH) else {
            return true;
        };
        m.len() as u32 != size || dur.as_secs() as u32 != mtime_s || dur.subsec_nanos() != mtime_ns
    }
}

fn scan_repo(
    dir: &Path,
    stop_on_unstaged: bool,
    mut names: Option<&mut HashSet<String>>,
) -> Option<RepoStatus> {
    let (work, gitdir) = find_repo(dir)?;
    let data = fs::read(gitdir.join("index")).ok()?;
    let u32_at = |o: usize| {
        data.get(o..o + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let version = u32_at(4)?;
    if data.get(..4)? != b"DIRC" || !matches!(version, 2..=4) {
        return None;
    }
    let count = u32_at(8)? as usize;
    if count > MAX_INDEX_ENTRIES {
        return None;
    }
    let mut off = 12;
    let mut prev_name: Vec<u8> = Vec::new();
    let mut unstaged = false;
    let mut index_entries: Vec<(String, Oid)> = Vec::with_capacity(count);
    for _ in 0..count {
        let (mtime_s, mtime_ns, mode, size) = (
            u32_at(off + 8)?,
            u32_at(off + 12)?,
            u32_at(off + 24)?,
            u32_at(off + 36)?,
        );
        let is_gitlink = (mode & 0o170000) == 0o160000;
        let oid_slice = data.get(off + 40..off + 60)?;
        let mut oid = [0u8; 20];
        oid.copy_from_slice(oid_slice);
        let flags = u16::from_be_bytes([*data.get(off + 60)?, *data.get(off + 61)?]);
        if (flags >> 12) & 3 != 0 {
            // Unmerged conflict entry in the index.
            unstaged = true;
        }
        let ext = version >= 3 && flags & 0x4000 != 0;
        let name_off = if ext { 64 } else { 62 };
        let rel: String = if version == 4 {
            let mut p = off + name_off;
            let mut b = *data.get(p)?;
            p += 1;
            let mut strip = (b & 0x7f) as usize;
            while b & 0x80 != 0 {
                b = *data.get(p)?;
                p += 1;
                strip = strip.checked_add(1)?.checked_shl(7)? | ((b & 0x7f) as usize);
            }
            let keep = prev_name.len().checked_sub(strip)?;
            let len = data.get(p..)?.iter().position(|&c| c == 0)?;
            prev_name.truncate(keep);
            prev_name.extend_from_slice(&data[p..p + len]);
            off = p + len + 1;
            std::str::from_utf8(&prev_name).ok()?.to_string()
        } else {
            let len = data.get(off + name_off..)?.iter().position(|&b| b == 0)?;
            let s = std::str::from_utf8(&data[off + name_off..off + name_off + len])
                .ok()?
                .to_string();
            // v2/v3 entries are NUL-padded to an 8-byte multiple.
            off += (name_off + len + 8) & !7;
            s
        };
        if !unstaged {
            match fs::symlink_metadata(work.join(&rel)) {
                Ok(m) => {
                    // Submodules (gitlink mode 0160000) store size=0, mtime=0 in the index.
                    if !is_gitlink && meta_differs(&m, size, mtime_s, mtime_ns) {
                        unstaged = true;
                    }
                }
                Err(_) => unstaged = true,
            }
        }
        if unstaged && stop_on_unstaged {
            return Some(RepoStatus {
                unstaged: true,
                staged: false,
            });
        }
        if let Some(names) = names.as_deref_mut() {
            names.insert(rel.clone());
        }
        index_entries.push((rel, oid));
    }

    let common = common_dir(&gitdir);
    let staged = match resolve_head(&gitdir, &common) {
        Some(HeadState::Unborn) => !index_entries.is_empty(),
        Some(HeadState::Commit(commit_oid)) => {
            match head_tree_entries(&common, &commit_oid, MAX_INDEX_ENTRIES) {
                Some(head_map) => {
                    head_map.len() != index_entries.len()
                        || index_entries
                            .iter()
                            .any(|(path, oid)| head_map.get(path) != Some(oid))
                }
                None => false,
            }
        }
        None => false,
    };

    Some(RepoStatus { unstaged, staged })
}

/// `merge`, `rebase`, `cherry-pick`, `revert` or `bisect` while one is in progress.
pub fn git_state(dir: &Path) -> Option<&'static str> {
    let (_, gitdir) = find_repo(dir)?;
    let has = |n: &str| gitdir.join(n).exists();
    if has("rebase-merge") || has("rebase-apply") {
        Some("rebase")
    } else if has("MERGE_HEAD") {
        Some("merge")
    } else if has("CHERRY_PICK_HEAD") {
        Some("cherry-pick")
    } else if has("REVERT_HEAD") {
        Some("revert")
    } else if has("BISECT_LOG") {
        Some("bisect")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_marker_follows_tracked_changes() {
        let root = std::env::temp_dir().join(format!("sc-dirty-{}", std::process::id()));
        fs::create_dir_all(&root).expect("mkdir");
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-C"])
                .arg(&root)
                .args(args)
                .output()
                .expect("git")
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q", "."]);
        fs::write(root.join("a.txt"), "one").expect("write");
        fs::create_dir_all(root.join("d")).expect("mkdir");
        fs::write(root.join("d/b.txt"), "two").expect("write");
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "x"]);
        assert_eq!(git_dirty(&root), Some(false));
        fs::write(root.join("d/b.txt"), "changed!").expect("write");
        assert_eq!(git_dirty(&root.join("d")), Some(true));
        git(&["checkout", "-q", "--", "."]);
        assert_eq!(git_dirty(&root), Some(false));
        fs::remove_file(root.join("a.txt")).expect("rm");
        assert_eq!(git_dirty(&root), Some(true));
        git(&["checkout", "-q", "--", "."]);
        assert_eq!(git_dirty(&root), Some(false));

        assert!(!git_untracked(&root), "everything is tracked");
        fs::write(root.join(".git/info/exclude"), "*.log\n").expect("write");
        fs::write(root.join("x.log"), "ignored").expect("write");
        assert!(!git_untracked(&root), "ignored files do not count");
        fs::write(root.join("d/new"), "new").expect("write");
        assert!(git_untracked(&root.join("d")));
        fs::remove_file(root.join("d/new")).expect("rm");

        // staged-only changes (modify + `git add`, and new file + `git add`) are detected
        fs::write(root.join("d/b.txt"), "staged-edit").expect("write");
        git(&["add", "d/b.txt"]);
        assert_eq!(
            git_status(&root),
            Some(RepoStatus {
                unstaged: false,
                staged: true
            })
        );
        assert_eq!(git_dirty(&root), Some(true));
        git(&["commit", "-q", "-m", "second"]);
        assert_eq!(git_dirty(&root), Some(false));

        // packed objects + packed-refs (`git gc`) and index v4 both work without a subprocess
        git(&["gc", "--quiet"]);
        git(&["update-index", "--index-version", "4"]);
        assert_eq!(git_dirty(&root), Some(false));
        fs::write(root.join("d/c.txt"), "new-staged").expect("write");
        git(&["add", "d/c.txt"]);
        assert_eq!(git_dirty(&root), Some(true));
        git(&["reset", "-q", "HEAD", "--", "d/c.txt"]);
        fs::remove_file(root.join("d/c.txt")).expect("rm");
        assert_eq!(git_dirty(&root), Some(false));
        assert_eq!(git_stash_count(&root), 0);
        fs::write(root.join("a.txt"), "stashed").expect("write");
        git(&["stash", "push", "-q", "-m", "wip"]);
        assert_eq!(git_stash_count(&root), 1);

        assert_eq!(
            git_dirty(&std::env::temp_dir().join("sc-no-repo-here")),
            None
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn git_branch_from_head_files() {
        let root = std::env::temp_dir().join(format!("sc-prompt-{}", std::process::id()));
        let repo = root.join("repo");
        fs::create_dir_all(repo.join(".git")).expect("mkdir");
        fs::create_dir_all(repo.join("src/deep")).expect("mkdir");
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feature/x\n").expect("write");
        assert_eq!(
            git_branch(&repo.join("src/deep")).as_deref(),
            Some("feature/x")
        );
        fs::write(repo.join(".git/HEAD"), "0123456789abcdef\n").expect("write");
        assert_eq!(git_branch(&repo).as_deref(), Some("0123456"));
        // worktree style `.git` file
        let wt = root.join("wt");
        fs::create_dir_all(&wt).expect("mkdir");
        let gitdir = root.join("gitdir");
        fs::create_dir_all(&gitdir).expect("mkdir");
        fs::write(gitdir.join("HEAD"), "ref: refs/heads/wt-branch\n").expect("write");
        fs::write(wt.join(".git"), format!("gitdir: {}\n", gitdir.display())).expect("write");
        assert_eq!(git_branch(&wt).as_deref(), Some("wt-branch"));
        assert_eq!(git_branch(&root.join("none")), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn repository_state_files() {
        let root = std::env::temp_dir().join(format!("sc-gitstate-{}", std::process::id()));
        fs::create_dir_all(root.join(".git")).expect("mkdir");
        assert_eq!(git_state(&root), None);
        fs::write(root.join(".git/MERGE_HEAD"), "x").expect("write");
        assert_eq!(git_state(&root), Some("merge"));
        fs::create_dir_all(root.join(".git/rebase-merge")).expect("mkdir");
        assert_eq!(git_state(&root), Some("rebase"), "rebase wins over merge");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn segment_combines_branch_state_and_dirty() {
        let root = std::env::temp_dir().join(format!("sc-gitseg-{}", std::process::id()));
        fs::create_dir_all(root.join(".git")).expect("mkdir");
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").expect("write");
        fs::write(root.join(".git/CHERRY_PICK_HEAD"), "x").expect("write");
        let env = |_: &str| None;
        let ctx = Ctx {
            cwd: &root,
            home: None,
            cache_dir: None,
            env: &env,
            opt: &env,
        };
        let segs = Git.segments(&ctx);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].parts[0], ("main".to_string(), Tone::Git));
        assert_eq!(segs[0].parts[1], ("|cherry-pick".to_string(), Tone::Warn));
        assert!(Git
            .segments(&Ctx {
                cwd: &std::env::temp_dir().join("sc-nogit-here"),
                home: None,
                cache_dir: None,
                env: &env,
                opt: &env,
            })
            .is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
