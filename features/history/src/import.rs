//! Import existing shell history files (`~/.zsh_history`, `~/.bash_history`, `fish_history`) and
//! detect obvious inline credential tokens so they stay out of `history.db`.

use std::path::{Path, PathBuf};

use crate::db::Record;

/// Well-known API key and private-key prefixes that should never be stored in command history.
const SECRET_PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "sk-ant-",
    "sk-proj-",
    "xoxb-",
    "xoxp-",
    "-----BEGIN ",
];

/// True when `cmd` starts with a space (shell ignorespace convention), is blank, or carries a
/// recognisable credential token (GitHub/GitLab/Anthropic/OpenAI/Slack/AWS/PEM, env secrets,
/// Bearer/Basic headers, or `scheme://user:pass@host` URLs).
pub fn should_skip(cmd: &str) -> bool {
    if cmd.trim().is_empty() || cmd.starts_with(' ') {
        return true;
    }
    if SECRET_PREFIXES.iter().any(|p| cmd.contains(p)) {
        return true;
    }
    let lower = cmd.to_ascii_lowercase();
    if lower.contains("authorization: bearer ") || lower.contains("authorization: basic ") {
        return true;
    }
    // Inline credential env assignment: `FOO_TOKEN=...`, `DB_PASSWORD=...`, `API_SECRET=...`
    for tok in cmd.split_whitespace() {
        if let Some((lhs, rhs)) = tok.split_once('=') {
            if !rhs.is_empty() && !rhs.starts_with('$') {
                let k = lhs.to_ascii_uppercase();
                if k.ends_with("_TOKEN")
                    || k.ends_with("_SECRET")
                    || k.ends_with("_PASSWORD")
                    || k.ends_with("_API_KEY")
                    || k == "PASSWORD"
                    || k == "API_KEY"
                {
                    return true;
                }
            }
        }
        // `scheme://user:pass@host` URL with embedded password
        if let Some(rest) = tok.split_once("://").map(|(_, r)| r) {
            let auth = rest.split('/').next().unwrap_or("");
            if let Some((userinfo, host)) = auth.rsplit_once('@') {
                if !host.is_empty()
                    && userinfo
                        .split_once(':')
                        .is_some_and(|(u, p)| !u.is_empty() && !p.is_empty())
                {
                    return true;
                }
            }
        }
    }
    // AWS access key ID: `AKIA` followed by 16 uppercase alphanumeric characters.
    let bytes = cmd.as_bytes();
    for (i, w) in bytes.windows(20).enumerate() {
        if &w[..4] == b"AKIA"
            && w[4..]
                .iter()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && (i + 20 == bytes.len() || !bytes[i + 20].is_ascii_alphanumeric())
        {
            return true;
        }
    }
    false
}

/// Unmetafy raw zsh history bytes (`0x83` escapes the next byte XOR `0x20`).
fn unmetafy_zsh(bytes: &[u8]) -> String {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x83 && i + 1 < bytes.len() {
            out.push(bytes[i + 1] ^ 0x20);
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parse zsh history bytes (both `EXTENDED_HISTORY` `: ts:dur;cmd` with `\` line continuations and
/// plain one-command-per-line files).
pub fn parse_zsh(bytes: &[u8], fallback_ts: u64) -> Vec<Record> {
    let text = unmetafy_zsh(bytes);
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(first) = lines.next() {
        let mut full = first.to_string();
        while lines.peek().is_some()
            && full.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
        {
            full.pop();
            if let Some(next) = lines.next() {
                full.push('\n');
                full.push_str(next);
            }
        }
        let (when, duration_ms, command) = match full.strip_prefix(": ") {
            Some(rest) => match rest.split_once(';') {
                Some((meta, cmd)) => {
                    let mut it = meta.split(':');
                    let ts = it
                        .next()
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .unwrap_or(fallback_ts);
                    let dur_s = it
                        .next()
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .unwrap_or(0);
                    (ts, dur_s.saturating_mul(1000), cmd.to_string())
                }
                None => (fallback_ts, 0, full),
            },
            None => (fallback_ts, 0, full),
        };
        if !should_skip(&command) {
            out.push(Record {
                when,
                exit: 0,
                duration_ms,
                cwd: String::new(),
                command,
            });
        }
    }
    out
}

/// Parse bash history (`#<epoch>` timestamp lines optional).
pub fn parse_bash(bytes: &[u8], fallback_ts: u64) -> Vec<Record> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    let mut pending_ts: Option<u64> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('#') {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                pending_ts = rest.parse::<u64>().ok();
                continue;
            }
        }
        let when = pending_ts.take().unwrap_or(fallback_ts);
        if !should_skip(line) {
            out.push(Record {
                when,
                exit: 0,
                duration_ms: 0,
                cwd: String::new(),
                command: line.to_string(),
            });
        }
    }
    out
}

fn unescape_fish(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Parse fish `fish_history` (`- cmd: ...` followed by optional `  when: <epoch>`).
pub fn parse_fish(bytes: &[u8], fallback_ts: u64) -> Vec<Record> {
    let text = String::from_utf8_lossy(bytes);
    let mut out: Vec<Record> = Vec::new();
    let mut current_cmd: Option<String> = None;
    let mut current_ts: u64 = fallback_ts;
    let flush = |cmd: &mut Option<String>, ts: u64, out: &mut Vec<Record>| {
        if let Some(c) = cmd.take() {
            if !should_skip(&c) {
                out.push(Record {
                    when: ts,
                    exit: 0,
                    duration_ms: 0,
                    cwd: String::new(),
                    command: c,
                });
            }
        }
    };
    for line in text.lines() {
        if let Some(raw) = line.strip_prefix("- cmd: ") {
            flush(&mut current_cmd, current_ts, &mut out);
            current_cmd = Some(unescape_fish(raw));
            current_ts = fallback_ts;
        } else if let Some(ts_raw) = line.trim_start().strip_prefix("when:") {
            if let Ok(ts) = ts_raw.trim().parse::<u64>() {
                current_ts = ts;
            }
        }
    }
    flush(&mut current_cmd, current_ts, &mut out);
    out
}

/// Standard shell history locations to inspect when `shellcraft hist import` is given no path.
pub fn default_sources(
    home: Option<&Path>,
    xdg_data: Option<&Path>,
    shell_filter: Option<&str>,
) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    let want = |s: &str| shell_filter.map_or(true, |f| f.eq_ignore_ascii_case(s));
    if let Some(h) = home {
        if want("zsh") {
            out.push(("zsh", h.join(".zsh_history")));
        }
        if want("bash") {
            out.push(("bash", h.join(".bash_history")));
        }
    }
    if want("fish") {
        let fish_base = xdg_data
            .map(Path::to_path_buf)
            .or_else(|| home.map(|h| h.join(".local/share")));
        if let Some(base) = fish_base {
            out.push(("fish", base.join("fish/fish_history")));
        }
    }
    out
}

/// Guess format (`zsh`, `bash`, `fish`) from an explicit flag, file name, or content prefix.
pub fn detect_kind<'a>(explicit: Option<&'a str>, path: &Path, bytes: &[u8]) -> &'a str {
    if let Some(s) = explicit {
        return s;
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if name.contains("fish") || bytes.starts_with(b"- cmd: ") {
        "fish"
    } else if name.contains("zsh") || bytes.starts_with(b": ") {
        "zsh"
    } else {
        "bash"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_spaces_and_common_tokens() {
        assert!(should_skip(""));
        assert!(should_skip(" export SECRET=1"));
        assert!(should_skip(
            "curl -H 'Authorization: Bearer ghp_1234567890abcdef'"
        ));
        assert!(should_skip(
            "AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE aws s3 ls"
        ));
        assert!(!should_skip("git status"));
        assert!(!should_skip("echo AKIA_NOT_20_CHARS"));
    }

    #[test]
    fn parses_zsh_bash_and_fish_formats() {
        let zsh = b": 1700000001:3;cargo test\n: 1700000005:0;echo one\\\ntwo\n secret\nplain ls\n";
        let zr = parse_zsh(zsh, 99);
        assert_eq!(zr.len(), 3);
        assert_eq!(
            (zr[0].when, zr[0].duration_ms, zr[0].command.as_str()),
            (1_700_000_001, 3000, "cargo test")
        );
        assert_eq!(zr[1].command, "echo one\ntwo");
        assert_eq!((zr[2].when, zr[2].command.as_str()), (99, "plain ls"));

        let bash = b"#1700000010\ngit pull\n#not_a_timestamp\necho ok\n";
        let br = parse_bash(bash, 50);
        assert_eq!(br.len(), 3);
        assert_eq!(
            (br[0].when, br[0].command.as_str()),
            (1_700_000_010, "git pull")
        );

        let fish = b"- cmd: git commit -m 'hi\\nthere'\n  when: 1700000020\n- cmd:  private\n  when: 1700000021\n";
        let fr = parse_fish(fish, 10);
        assert_eq!(fr.len(), 1);
        assert_eq!(
            (fr[0].when, fr[0].command.as_str()),
            (1_700_000_020, "git commit -m 'hi\nthere'")
        );
    }
}
