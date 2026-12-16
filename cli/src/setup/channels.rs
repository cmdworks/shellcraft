//! `shellcraft copy`: cross-platform clipboard helper with OSC 52 fallback over SSH.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
use clap::Args;

#[derive(Args)]
pub struct CopyArgs {
    /// File whose contents to copy (omit to read stdin)
    pub file: Option<PathBuf>,
    /// Copy the current working directory path (`copypath`)
    #[arg(long)]
    pub pwd: bool,
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn pipe_to_cmd(cmd: &str, args: &[&str], data: &[u8]) -> bool {
    let Ok(mut child) = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(data);
    }
    child.wait().is_ok_and(|s| s.success())
}

pub fn run_copy(args: CopyArgs) -> Result<()> {
    let bytes = if args.pwd {
        std::env::var("PWD")
            .ok()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .into_bytes()
    } else if let Some(path) = args.file {
        fs::read(&path).with_context(|| format!("reading {}", path.display()))?
    } else {
        let mut buf = Vec::new();
        io::stdin().lock().read_to_end(&mut buf)?;
        buf
    };

    // Over SSH, emit OSC 52 so the local terminal emulator updates its clipboard.
    let over_ssh = std::env::var_os("SSH_CONNECTION").is_some();
    if !over_ssh {
        #[cfg(target_os = "macos")]
        if pipe_to_cmd("pbcopy", &[], &bytes) {
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        if pipe_to_cmd("wl-copy", &[], &bytes)
            || pipe_to_cmd("xclip", &["-selection", "clipboard"], &bytes)
            || pipe_to_cmd("xsel", &["--clipboard", "--input"], &bytes)
        {
            return Ok(());
        }
        #[cfg(windows)]
        if pipe_to_cmd("clip", &[], &bytes) {
            return Ok(());
        }
    }
    if bytes.len() > 74_994 {
        bail!(
            "OSC 52 clipboard payload too large ({} bytes; max 74994)",
            bytes.len()
        );
    }
    // OSC 52 fallback (works over SSH and in modern terminals like Ghostty/WezTerm/Kitty/iTerm2).
    let b64 = base64_encode(&bytes);
    print!("\x1b]52;c;{b64}\x07");
    io::stdout().flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_encodes_rfc4648() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }
}
