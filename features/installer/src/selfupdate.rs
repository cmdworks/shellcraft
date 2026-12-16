//! `shellcraft update` for shellcraft itself: look at `<base>/version.txt`, and when it is newer
//! download `<base>/shellcraft-<triple>.tar.gz`, check its `.sha256`, and replace the running
//! binary. The release layout is produced by `scripts/release.sh`.

use std::path::Path;

use anyhow::{bail, Context, Result};
use shellcraft_platform as platform;

use crate::download;

/// Where releases are published (GitHub's "latest release" redirect). `SHELLCRAFT_UPDATE_URL`
/// overrides it.
pub const DEFAULT_BASE: &str = "https://github.com/cmdworks/shellcraft/releases/latest/download";

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    UpToDate(String),
    Available(String),
    Updated {
        from: String,
        to: String,
    },
    /// A package manager owns this binary; the string is what to run instead.
    Managed(&'static str),
}

fn parts(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches('v')
        .split('.')
        .map(|p| {
            p.split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap_or("0")
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut ia = a.split('.');
    let mut ib = b.split('.');
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (Some(sa), Some(sb)) => {
                let da = !sa.is_empty() && sa.bytes().all(|c| c.is_ascii_digit());
                let db = !sb.is_empty() && sb.bytes().all(|c| c.is_ascii_digit());
                let ord = match (da, db) {
                    (true, true) => sa
                        .parse::<u64>()
                        .unwrap_or(0)
                        .cmp(&sb.parse::<u64>().unwrap_or(0)),
                    // SemVer 2.0: numeric pre-release identifiers have lower precedence than non-numeric.
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => sa.cmp(sb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Is `latest` a higher version than `current`? Dotted numbers compare numerically; with equal
/// numbers a release is newer than its pre-release (`0.1.0` over `0.1.0-alpha`), and pre-release
/// segments compare numerically when dotted (`0.1.0-alpha.10` over `0.1.0-alpha.3`).
pub fn newer(latest: &str, current: &str) -> bool {
    let split = |v: &str| {
        let v = v.trim().trim_start_matches('v');
        let v = v.split_once('+').map_or(v, |(main, _)| main);
        let (num, pre) = v.split_once('-').map_or((v, ""), |(n, p)| (n, p));
        (parts(num), pre.to_string())
    };
    let ((mut a, pa), (mut b, pb)) = (split(latest), split(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    match a.cmp(&b) {
        std::cmp::Ordering::Equal => match (pa.is_empty(), pb.is_empty()) {
            (true, false) => true,
            (false, true) | (true, true) => false,
            (false, false) => cmp_prerelease(&pa, &pb) == std::cmp::Ordering::Greater,
        },
        other => other == std::cmp::Ordering::Greater,
    }
}

/// Trusted Ed25519 release public keys (64-hex each), from build-time or runtime
/// `SHELLCRAFT_RELEASE_PUBKEY` (comma- or whitespace-separated).
pub fn trusted_release_keys() -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |raw: &str| {
        for k in raw.split(|c: char| c == ',' || c.is_ascii_whitespace()) {
            let k = k.trim();
            if !k.is_empty() && !out.iter().any(|e| e == k) {
                out.push(k.to_string());
            }
        }
    };
    if let Some(built_in) = option_env!("SHELLCRAFT_RELEASE_PUBKEY") {
        push(built_in);
    }
    if let Ok(runtime) = std::env::var("SHELLCRAFT_RELEASE_PUBKEY") {
        push(&runtime);
    }
    out
}

fn managed(exe: &Path) -> Option<&'static str> {
    let p = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
    let s = p.to_string_lossy();
    (s.contains("/Cellar/") || s.contains("/homebrew/")).then_some("brew upgrade shellcraft")
}

/// Check `base` for a newer version than `current`; unless `check_only`, install it over `exe`.
pub fn run(base: &str, current: &str, exe: &Path, check_only: bool) -> Result<Outcome> {
    run_with_keys(base, current, exe, check_only, &trusted_release_keys())
}

/// Like [`run`], verifying Ed25519 `.sig` files when `keys` is non-empty.
pub fn run_with_keys(
    base: &str,
    current: &str,
    exe: &Path,
    check_only: bool,
    keys: &[String],
) -> Result<Outcome> {
    if let Some(how) = managed(exe) {
        return Ok(Outcome::Managed(how));
    }
    let text = download::fetch(&format!("{base}/version.txt"))
        .context("looking for a newer shellcraft")?;
    if !keys.is_empty() {
        let sig = download::fetch(&format!("{base}/version.txt.sig"))
            .context("release signature missing (version.txt.sig)")?;
        download::verify_signature(&text, &String::from_utf8_lossy(&sig), keys)
            .context("verifying signature of version.txt")?;
    }
    let version_body = String::from_utf8_lossy(&text);
    let latest = version_body.lines().next().unwrap_or("").trim().to_string();
    if latest.is_empty()
        || !latest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+v".contains(c))
    {
        bail!("{base}/version.txt does not hold a version");
    }
    if !newer(&latest, current) {
        return Ok(Outcome::UpToDate(current.to_string()));
    }
    if check_only {
        return Ok(Outcome::Available(latest));
    }
    let triple = platform::release_triple().context("no release build for this system")?;
    let asset = format!("shellcraft-{triple}.tar.gz");
    // Optional `<sha256>  <asset>` lines inside the signed version.txt cryptographically bind the
    // release version to the exact archive digest, preventing signed rollback/mix-and-match.
    let pinned_sha256 = version_body.lines().skip(1).find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        (name == asset && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_string())
    });
    let real_exe = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
    let expected_name = if cfg!(windows) {
        "shellcraft.exe"
    } else {
        "shellcraft"
    };
    if real_exe.file_name().and_then(|n| n.to_str()) != Some(expected_name) {
        bail!("the running program is not called `{expected_name}`; update it by hand");
    }
    let dir = real_exe
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .context("the binary has no folder")?;
    download::install_signed_pinned(
        base,
        &asset,
        expected_name,
        dir,
        keys,
        pinned_sha256.as_deref(),
    )
    .with_context(|| format!("updating {} (is the folder writable?)", real_exe.display()))?;
    Ok(Outcome::Updated {
        from: current.to_string(),
        to: latest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_dotted_versions() {
        assert!(newer("0.2.0", "0.1.9") && newer("1.0", "0.9.9") && newer("v0.1.1", "0.1.0"));
        assert!(!newer("0.1.0", "0.1.0") && !newer("0.1.0", "0.2.0") && !newer("0.1", "0.1.0"));
        assert!(
            newer("0.1.0.1", "0.1.0") && newer("0.10.0", "0.9.0"),
            "numeric, not text, order"
        );
        assert!(
            newer("0.1.0", "0.1.0-alpha") && !newer("0.1.0-alpha", "0.1.0"),
            "a release beats its pre-release"
        );
        assert!(newer("0.1.0-beta", "0.1.0-alpha") && !newer("0.1.0-alpha", "0.1.0-alpha"));
        assert!(newer("0.1.1-alpha", "0.1.0") && !newer("0.1.0-alpha", "0.1.1"));
        assert!(
            newer("0.1.0-alpha.10", "0.1.0-alpha.3")
                && !newer("0.1.0-alpha.3", "0.1.0-alpha.10")
                && newer("0.1.0-alpha.3.1", "0.1.0-alpha.3")
                && newer("0.1.0-beta.1", "0.1.0-alpha.10")
                && !newer("0.1.0-alpha.3+build9", "0.1.0-alpha.3+build1"),
            "dotted pre-release numbers and build metadata follow SemVer"
        );
    }

    #[test]
    fn homebrew_binaries_are_left_to_homebrew() {
        assert_eq!(
            managed(Path::new(
                "/opt/homebrew/Cellar/shellcraft/0.1.0/bin/shellcraft"
            )),
            Some("brew upgrade shellcraft")
        );
        assert_eq!(managed(Path::new("/home/u/.local/bin/shellcraft")), None);
    }
}
