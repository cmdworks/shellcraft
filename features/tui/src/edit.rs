//! Small, comment-preserving edits of `shellcraft.toml` text, and a line diff for the review screen.

fn is_table_header(line: &str, section: &str) -> bool {
    let t = line.trim();
    let Some(rest) = t.strip_prefix('[') else {
        return false;
    };
    let Some((inner, after)) = rest.split_once(']') else {
        return false;
    };
    let after = after.trim();
    inner.trim() == section && (after.is_empty() || after.starts_with('#'))
}

fn is_any_table_header(line: &str) -> bool {
    let t = line.trim();
    if !t.starts_with('[') {
        return false;
    }
    let body = t
        .strip_prefix("[[")
        .and_then(|s| s.split_once("]]"))
        .or_else(|| t.strip_prefix('[').and_then(|s| s.split_once(']')));
    body.is_some_and(|(_, after)| {
        let a = after.trim();
        a.is_empty() || a.starts_with('#')
    })
}

/// Set `key = value` in `[section]` (created when missing), keeping everything else. `value` is a
/// TOML literal such as `true` or `"nord"`.
pub fn set_value(text: &str, section: &str, key: &str, value: &str) -> String {
    let header = format!("[{section}]");
    let line = format!("{key} = {value}");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let Some(h) = lines.iter().position(|l| is_table_header(l, section)) else {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(header);
        lines.push(line);
        return lines.join("\n") + "\n";
    };
    // Walk lines inside the section, tracking triple-quoted strings and `[`..`]` bracket depth so
    // lines starting with `[` inside multiline values do not look like a new table header.
    let mut end = lines.len();
    let mut in_ml: Option<&str> = None;
    let mut brackets: i32 = 0;
    for (idx, l) in lines.iter().enumerate().skip(h + 1) {
        if in_ml.is_none() && brackets == 0 && is_any_table_header(l) {
            end = idx;
            break;
        }
        update_toml_state(l, &mut in_ml, &mut brackets);
    }
    let is_key = |l: &String| {
        let t = l.trim_start();
        t.strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let mut found = None;
    let (mut ml, mut br) = (None, 0i32);
    for (i, l) in lines[h + 1..end].iter().enumerate() {
        if ml.is_none() && br == 0 && is_key(l) {
            found = Some(h + 1 + i);
            break;
        }
        update_toml_state(l, &mut ml, &mut br);
    }
    match found {
        Some(start) => {
            let mut stop = start;
            let (mut ml2, mut br2) = (None, 0i32);
            update_toml_state(&lines[start], &mut ml2, &mut br2);
            while (ml2.is_some() || br2 > 0) && stop + 1 < end {
                stop += 1;
                update_toml_state(&lines[stop], &mut ml2, &mut br2);
            }
            lines.splice(start..=stop, [line]);
        }
        None => lines.insert(h + 1, line),
    }
    lines.join("\n") + "\n"
}

fn update_toml_state(line: &str, in_ml: &mut Option<&'static str>, brackets: &mut i32) {
    let b = line.as_bytes();
    let mut i = 0;
    let mut in_sq = false;
    let mut in_dq = false;
    while i < b.len() {
        if let Some(delim) = *in_ml {
            let db = delim.as_bytes();
            if b[i..].starts_with(db) {
                *in_ml = None;
                i += 3;
                continue;
            }
            if delim == "\"\"\"" && b[i] == b'\\' {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_dq {
            if b[i] == b'\\' {
                i += 2;
                continue;
            }
            if b[i] == b'"' {
                in_dq = false;
            }
            i += 1;
            continue;
        }
        if in_sq {
            if b[i] == b'\'' {
                in_sq = false;
            }
            i += 1;
            continue;
        }
        if b[i] == b'#' {
            break;
        }
        if b[i..].starts_with(b"\"\"\"") {
            *in_ml = Some("\"\"\"");
            i += 3;
            continue;
        }
        if b[i..].starts_with(b"'''") {
            *in_ml = Some("'''");
            i += 3;
            continue;
        }
        match b[i] {
            b'"' => in_dq = true,
            b'\'' => in_sq = true,
            b'[' => *brackets += 1,
            b']' => *brackets = (*brackets - 1).max(0),
            _ => {}
        }
        i += 1;
    }
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Same(String),
    Removed(String),
    Added(String),
}

/// Line diff by longest common subsequence (configs are tiny).
pub fn diff(old: &str, new: &str) -> Vec<Change> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let mut lcs = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(Change::Same(a[i].to_string()));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(Change::Removed(a[i].to_string()));
            i += 1;
        } else {
            out.push(Change::Added(b[j].to_string()));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| Change::Removed((*l).to_string())));
    out.extend(b[j..].iter().map(|l| Change::Added((*l).to_string())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use shellcraft_core::Config;

    #[test]
    fn sets_existing_and_missing_keys_and_sections() {
        let text = "# my config\n[theme]\n# pick one\nname = \"nord\"\n[prompt]\nbuiltin = true\n";
        let t = set_value(text, "theme", "name", "\"dracula\"");
        assert!(
            t.contains("name = \"dracula\"")
                && t.contains("# pick one")
                && t.contains("# my config")
        );
        let t = set_value(&t, "prompt", "symbol", "\">\"");
        assert!(
            t.contains("[prompt]\nsymbol = \">\"\nbuiltin = true"),
            "{t}"
        );
        let t = set_value(&t, "plugin.docker", "enabled", "false");
        assert!(t.ends_with("[plugin.docker]\nenabled = false\n"), "{t}");
        assert!(Config::from_toml(&t).is_ok(), "{t}");
        // a key that merely starts the same is not the key
        let t = set_value("[a]\nnamespace = 1\n", "a", "name", "2");
        assert!(t.contains("name = 2") && t.contains("namespace = 1"));
    }

    #[test]
    fn diff_marks_changes_only() {
        let d = diff("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!(
            d,
            vec![
                Change::Same("a".into()),
                Change::Removed("b".into()),
                Change::Added("B".into()),
                Change::Same("c".into()),
                Change::Added("d".into()),
            ]
        );
        assert!(diff("x\n", "x\n")
            .iter()
            .all(|c| matches!(c, Change::Same(_))));
    }
}
