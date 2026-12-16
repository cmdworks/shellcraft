//! Native tool download: fetch a release archive, verify its published SHA-256, install the binary.
//!
//! The checksum comes from the release's own `.sha256` file, so it catches corrupted or
//! truncated downloads but not a compromised release. Plain HTTP is accepted only for loopback.

use std::fs;
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// tool name, binary name, release download base URL, archive name (`{triple}` is replaced)
pub const SOURCES: &[(&str, &str, &str, &str)] = &[
    (
        "starship",
        "starship",
        "https://github.com/starship/starship/releases/latest/download",
        "starship-{triple}.tar.gz",
    ),
    (
        "atuin",
        "atuin",
        "https://github.com/atuinsh/atuin/releases/latest/download",
        "atuin-{triple}.tar.gz",
    ),
];

/// SHA-256 of `bytes` as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// First word of a `.sha256` file (`<hash>` or `<hash>  <name>`), if it is 64 hex digits.
fn parse_checksum(text: &str) -> Option<String> {
    let w = text.split_whitespace().next()?.to_ascii_lowercase();
    (w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit())).then_some(w)
}

fn is_allowed_url(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    authority == "127.0.0.1"
        || authority
            .strip_prefix("127.0.0.1:")
            .is_some_and(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
}

pub fn fetch(url: &str) -> Result<Vec<u8>> {
    if !is_allowed_url(url) {
        bail!("refusing non-https url {url}");
    }
    let agent: ureq::Agent = if url.starts_with("https://") {
        ureq::Agent::config_builder()
            .https_only(true)
            .build()
            .into()
    } else {
        ureq::Agent::new_with_defaults()
    };
    let mut resp = agent
        .get(url)
        .call()
        .with_context(|| format!("downloading {url}"))?;
    resp.body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .with_context(|| format!("reading {url}"))
}

/// The file `bin` inside a `.tar.gz`: a bare name matches by file name anywhere in the archive,
/// a path (`bin/tool`) matches the whole entry path (a leading `./` is ignored).
pub fn extract_binary(targz: &[u8], bin: &str) -> Result<Vec<u8>> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(targz));
    for entry in archive.entries()? {
        let entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.into_owned();
        let hit = if bin.contains('/') {
            path.strip_prefix("./").unwrap_or(&path) == Path::new(bin)
        } else {
            path.file_name().is_some_and(|n| n == bin)
        };
        if hit {
            let mut data = Vec::new();
            entry.take(MAX_BYTES + 1).read_to_end(&mut data)?;
            if data.len() as u64 > MAX_BYTES {
                bail!("`{bin}` exceeds maximum allowed decompressed size ({MAX_BYTES} bytes)");
            }
            return Ok(data);
        }
    }
    bail!("`{bin}` not found in the archive")
}

/// Read a plugin's prebuilt artifact and check its SHA-256.
///
/// `https://` (and loopback `http://`) URLs are downloaded. A `file://` URL or a bare file name is
/// only accepted when `dev_dir` is given (`SHELLCRAFT_DEV_ARTIFACTS`), and then only for files
/// inside that directory: development without a network, never a way to read arbitrary files.
pub fn read_artifact(url: &str, sha256: &str, dev_dir: Option<&Path>) -> Result<Vec<u8>> {
    let bytes = if is_allowed_url(url) {
        fetch(url)?
    } else {
        let Some(dir) = dev_dir else {
            bail!(
                "{url}: only https URLs are downloaded; set SHELLCRAFT_DEV_ARTIFACTS=<dir> to use local files while developing"
            );
        };
        let name = url.strip_prefix("file://").unwrap_or(url);
        let path = if Path::new(name).is_absolute() {
            PathBuf::from(name)
        } else {
            dir.join(name)
        };
        let (path, dir) = (path.canonicalize(), dir.canonicalize());
        let (Ok(path), Ok(dir)) = (path, dir) else {
            bail!("{url}: not found in the development artifacts directory");
        };
        if !path.starts_with(&dir) {
            bail!("{url}: outside the development artifacts directory");
        }
        fs::read(&path).with_context(|| format!("reading {}", path.display()))?
    };
    let have = sha256_hex(&bytes);
    if !have.eq_ignore_ascii_case(sha256) {
        bail!("{url}: checksum mismatch (expected {sha256}, got {have})");
    }
    Ok(bytes)
}

/// Decode `N` bytes from `N * 2` hex digits.
fn unhex<const N: usize>(s: &str) -> Result<[u8; N]> {
    let s = s.trim();
    if s.len() != N * 2 || !s.is_ascii() {
        bail!("expected {} hex digits", N * 2);
    }
    let mut out = [0u8; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).context("not hex")?;
    }
    Ok(out)
}

/// Verify an Ed25519 hex signature over `bytes` against any key in `keys`.
pub fn verify_signature(bytes: &[u8], sig_hex: &str, keys: &[String]) -> Result<()> {
    let sig = Signature::from_bytes(&unhex::<64>(sig_hex).context("bad signature")?);
    let mut valid_key = false;
    for k in keys {
        let bytes_k = unhex::<32>(k).context("bad release public key")?;
        let vk = VerifyingKey::from_bytes(&bytes_k).context("bad release public key")?;
        valid_key = true;
        if vk.verify(bytes, &sig).is_ok() {
            return Ok(());
        }
    }
    if !valid_key {
        bail!("no valid release public key configured");
    }
    bail!("signature does not match any trusted release key")
}

/// Download `<base>/<asset>` and `<base>/<asset>.sha256`, verify, and install `bin` into `dest`.
pub fn install(base: &str, asset: &str, bin: &str, dest: &Path) -> Result<PathBuf> {
    install_signed(base, asset, bin, dest, &[])
}

/// Like [`install`], and when `keys` is non-empty also requires a valid Ed25519 `<asset>.sig`.
pub fn install_signed(
    base: &str,
    asset: &str,
    bin: &str,
    dest: &Path,
    keys: &[String],
) -> Result<PathBuf> {
    install_signed_pinned(base, asset, bin, dest, keys, None)
}

/// Like [`install_signed`], and when `pinned_sha256` is provided also requires the archive's
/// SHA-256 to match it (binding a signed `version.txt` to the exact release tarball).
pub fn install_signed_pinned(
    base: &str,
    asset: &str,
    bin: &str,
    dest: &Path,
    keys: &[String],
    pinned_sha256: Option<&str>,
) -> Result<PathBuf> {
    let archive = fetch(&format!("{base}/{asset}"))?;
    let sum_text = String::from_utf8_lossy(&fetch(&format!("{base}/{asset}.sha256"))?).into_owned();
    let expected = parse_checksum(&sum_text).context("checksum file has no sha256")?;
    let actual = sha256_hex(&archive);
    if actual != expected {
        bail!("checksum mismatch for {asset}: expected {expected}, got {actual}");
    }
    if let Some(pin) = pinned_sha256 {
        if !actual.eq_ignore_ascii_case(pin) {
            bail!(
                "version.txt digest mismatch for {asset}: signed version expects {pin}, got {actual}"
            );
        }
    }
    if !keys.is_empty() {
        let sig_bytes = fetch(&format!("{base}/{asset}.sig"))
            .with_context(|| format!("release signature missing ({asset}.sig)"))?;
        let sig_text = String::from_utf8_lossy(&sig_bytes);
        verify_signature(&archive, &sig_text, keys)
            .with_context(|| format!("verifying signature of {asset}"))?;
    }
    let data = extract_binary(&archive, bin)?;
    fs::create_dir_all(dest)?;
    let target = dest.join(bin);
    let tmp = dest.join(format!(".{bin}.tmp{}", std::process::id()));
    fs::write(&tmp, data)?;
    #[cfg(unix)]
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
    fs::rename(&tmp, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn targz(name: &str, body: &[u8]) -> Vec<u8> {
        let mut tar_bytes = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_bytes);
            let mut h = tar::Header::new_gnu();
            h.set_size(body.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, name, body).expect("append");
            b.finish().expect("finish");
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar_bytes).expect("gz");
        gz.finish().expect("gz finish")
    }

    /// Serve `routes` (path -> body) on a loopback port; returns the base URL.
    fn serve(routes: Vec<(String, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(routes.len()) {
                let mut s = stream.expect("conn");
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).expect("read");
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let body = routes
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, b)| b.clone());
                let head = if body.is_some() {
                    "200 OK"
                } else {
                    "404 Not Found"
                };
                let body = body.unwrap_or_default();
                let _ = write!(
                    s,
                    "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sc-dl-{name}-{}", std::process::id()))
    }

    #[test]
    fn installs_after_checksum_matches() {
        let archive = targz("pkg-1/tool", b"#!/bin/sh\necho hi\n");
        let sum = format!("{}  tool.tar.gz\n", sha256_hex(&archive));
        let base = serve(vec![
            ("/tool.tar.gz".into(), archive),
            ("/tool.tar.gz.sha256".into(), sum.into_bytes()),
        ]);
        let dest = temp("ok");
        let path = install(&base, "tool.tar.gz", "tool", &dest).expect("install");
        assert_eq!(fs::read(&path).expect("read"), b"#!/bin/sh\necho hi\n");
        assert_eq!(
            fs::metadata(&path).expect("meta").permissions().mode() & 0o111,
            0o111
        );
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn checksum_mismatch_installs_nothing() {
        let archive = targz("tool", b"payload");
        let bad = "0".repeat(64);
        let base = serve(vec![
            ("/tool.tar.gz".into(), archive),
            ("/tool.tar.gz.sha256".into(), bad.into_bytes()),
        ]);
        let dest = temp("bad");
        let err = install(&base, "tool.tar.gz", "tool", &dest).expect_err("must fail");
        assert!(err.to_string().contains("checksum mismatch"), "{err}");
        assert!(!dest.join("tool").exists());
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn missing_binary_and_bad_inputs_fail() {
        let archive = targz("other", b"x");
        assert!(extract_binary(&archive, "tool").is_err());
        assert!(
            fetch("http://example.com/x").is_err(),
            "plain http is refused"
        );
        assert!(fetch("ftp://x/y").is_err());
        assert_eq!(parse_checksum("zz"), None);
        assert_eq!(
            parse_checksum(&format!("{}  f", "A".repeat(64))),
            Some("a".repeat(64))
        );
    }
}
