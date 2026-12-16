//! `shellcraft pick`: fuzzy picker (fzf replacement). Reads lines from stdin, draws a small
//! inline list on the terminal (`/dev/tty`), prints the chosen line to stdout.

use std::fs::OpenOptions;
use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use crossterm::cursor::{Hide, MoveToColumn, MoveUp, Show};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::style::{Attribute, Print, SetAttribute};
use crossterm::terminal::{self, Clear, ClearType};
use crossterm::{queue, QueueableCommand};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// Indices of `items` matching `query`, best first (ties keep input order).
pub fn rank(items: &[String], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..items.len()).collect();
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pat = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut scored: Vec<(usize, u32)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            pat.score(Utf32Str::new(s, &mut buf), &mut matcher)
                .map(|sc| (i, sc))
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.into_iter().map(|(i, _)| i).collect()
}

/// Char positions of `text` matched by `query` (for highlighting).
fn match_positions(text: &str, query: &str) -> Vec<u32> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pat = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut idx = Vec::new();
    pat.indices(Utf32Str::new(text, &mut buf), &mut matcher, &mut idx);
    idx
}

/// Restores the terminal even if drawing fails.
struct RawGuard;
impl RawGuard {
    fn new() -> Result<Self> {
        terminal::enable_raw_mode().context("cannot put the terminal in raw mode")?;
        Ok(Self)
    }
}
impl Drop for RawGuard {
    fn drop(&mut self) {
        let mut err = io::stderr();
        let _ = crossterm::execute!(err, crossterm::cursor::Show);
        let _ = terminal::disable_raw_mode();
    }
}

/// What a key press does to the picker.
#[derive(Debug, PartialEq)]
enum Action {
    Type(char),
    Backspace,
    ClearQuery,
    Up,
    Down,
    PageUp,
    PageDown,
    ToggleScope,
    Accept,
    Cancel,
    None,
}

fn action(k: KeyEvent) -> Action {
    if k.kind == KeyEventKind::Release {
        return Action::None;
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    match k.code {
        KeyCode::Char('c' | 'g' | 'd') if ctrl => Action::Cancel,
        KeyCode::Char('p' | 'k') if ctrl => Action::Up,
        KeyCode::Char('n' | 'j') if ctrl => Action::Down,
        KeyCode::Char('u') if ctrl => Action::ClearQuery,
        KeyCode::Char('r') if ctrl => Action::ToggleScope,
        KeyCode::Char(c) if !ctrl => Action::Type(c),
        KeyCode::Backspace => Action::Backspace,
        KeyCode::Up => Action::Up,
        KeyCode::Down | KeyCode::Tab => Action::Down,
        KeyCode::PageUp => Action::PageUp,
        KeyCode::PageDown => Action::PageDown,
        KeyCode::Enter => Action::Accept,
        KeyCode::Esc => Action::Cancel,
        _ => Action::None,
    }
}

/// Terminal display columns occupied by `c` (0 for control/combining marks, 2 for wide CJK/emoji,
/// 1 otherwise).
fn display_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

fn char_width(c: char) -> usize {
    let u = c as u32;
    if c.is_control()
        || matches!(
            u,
            0x0300..=0x036F
                | 0x1AB0..=0x1AFF
                | 0x1DC0..=0x1DFF
                | 0x200B..=0x200F
                | 0x20D0..=0x20FF
                | 0xFE00..=0xFE0F
                | 0xFE20..=0xFE2F
                | 0xFEFF
                | 0xE0100..=0xE01EF
        )
    {
        0
    } else if matches!(
        u,
        0x1100..=0x115F
            | 0x2329..=0x232A
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFD
    ) {
        2
    } else {
        1
    }
}

/// Replace control characters (tabs, CR, ANSI escapes) with single spaces and clamp to `max_cols`
/// display columns so a line never wraps past the terminal edge.
fn truncate(s: &str, max_cols: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for raw in s.chars() {
        let c = if raw.is_control() { ' ' } else { raw };
        let w = char_width(c);
        if used + w > max_cols {
            break;
        }
        out.push(c);
        used += w;
    }
    out
}

/// Keep the rightmost `max_cols` display columns of `s` (prefixed with `…` when clipped), so the
/// query header always shows the cursor end without wrapping.
fn tail_cols(s: &str, max_cols: usize) -> String {
    if max_cols == 0 {
        return String::new();
    }
    let clean: Vec<char> = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let total: usize = clean.iter().map(|&c| char_width(c)).sum();
    if total <= max_cols {
        return clean.into_iter().collect();
    }
    if max_cols == 1 {
        return "…".to_string();
    }
    let budget = max_cols - 1;
    let mut kept = Vec::new();
    let mut used = 0usize;
    for &c in clean.iter().rev() {
        let w = char_width(c);
        if used + w > budget {
            break;
        }
        kept.push(c);
        used += w;
    }
    kept.reverse();
    let mut out = String::from("…");
    out.extend(kept);
    out
}

fn open_tty() -> Result<std::fs::File> {
    #[cfg(windows)]
    let path = "CONOUT$";
    #[cfg(not(windows))]
    let path = "/dev/tty";
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .or_else(|_| OpenOptions::new().write(true).open(path))
        .with_context(|| format!("no terminal ({path}) to draw on"))
}

/// Strip ANSI CSI/OSC escape sequences so preview lines cannot corrupt the picker UI.
fn strip_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            match it.peek().copied() {
                Some('[') => {
                    it.next();
                    for ch in it.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    it.next();
                    while let Some(ch) = it.next() {
                        if ch == '\x07' || (ch == '\x1b' && it.peek() == Some(&'\\')) {
                            if ch == '\x1b' {
                                it.next();
                            }
                            break;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// Shell-quote `s` for substituting `{}` into a `--preview` command safely.
#[cfg(not(windows))]
fn quote_preview(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Run `cmd_template` with `{}` replaced by `item` (300 ms limit) and return up to `max_lines`.
fn run_preview(cmd_template: &str, item: &str, max_lines: usize) -> Vec<String> {
    #[cfg(windows)]
    let spawned = {
        let placeholder = "\"!SHELLCRAFT_PREVIEW_ITEM!\"";
        let cmd = if cmd_template.contains("{}") {
            cmd_template.replace("{}", placeholder)
        } else {
            format!("{cmd_template} {placeholder}")
        };
        Command::new("cmd")
            .args(["/V:ON", "/C", &cmd])
            .env("SHELLCRAFT_PREVIEW_ITEM", item)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
    };
    #[cfg(not(windows))]
    let spawned = {
        let cmd = if cmd_template.contains("{}") {
            cmd_template.replace("{}", &quote_preview(item))
        } else {
            format!("{cmd_template} {}", quote_preview(item))
        };
        Command::new("sh")
            .args(["-c", &cmd])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
    };
    let Ok(mut child) = spawned else {
        return Vec::new();
    };
    let stdout = child.stdout.take();
    let reader = std::thread::spawn(move || -> Vec<String> {
        use std::io::Read;
        let Some(mut so) = stdout else {
            return Vec::new();
        };
        let mut buf = Vec::new();
        let _ = (&mut so).take(16 * 1024).read_to_end(&mut buf);
        // Drain remaining output so large files do not block the child on a full pipe.
        let _ = std::io::copy(&mut so, &mut std::io::sink());
        String::from_utf8_lossy(&buf)
            .lines()
            .take(max_lines)
            .map(strip_escapes)
            .collect()
    });
    let start = Instant::now();
    loop {
        if child.try_wait().ok().flatten().is_some() {
            break;
        }
        if start.elapsed() >= Duration::from_millis(300) {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    reader.join().unwrap_or_default()
}

/// Draw the list inline and return the chosen item, or `None` if cancelled.
pub fn interactive(items: &[String], initial: &str, height: u16) -> Result<Option<String>> {
    let (tx, rx) = mpsc::channel();
    for it in items {
        let _ = tx.send(it.clone());
    }
    drop(tx);
    interactive_stream(rx, initial, height, None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    All,
    Here,
    Ok,
}

impl Scope {
    fn next(self, has_cwd: bool) -> Self {
        match self {
            Self::All => {
                if has_cwd {
                    Self::Here
                } else {
                    Self::Ok
                }
            }
            Self::Here => Self::Ok,
            Self::Ok => Self::All,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Here => "here",
            Self::Ok => "ok",
        }
    }
}

fn split_meta(item: &str, meta: bool) -> (&str, Option<&str>) {
    if !meta {
        return (item, None);
    }
    match item.rsplit_once('\t') {
        Some((v, m)) => (v, Some(m)),
        None => (item, None),
    }
}

fn rank_scoped(
    items: &[String],
    query: &str,
    meta: bool,
    scope: Scope,
    cwd: Option<&str>,
) -> Vec<usize> {
    let keep = |item: &str| -> bool {
        if !meta || scope == Scope::All {
            return true;
        }
        let Some((_, m)) = item.rsplit_once('\t') else {
            return false;
        };
        let m = m.trim();
        match scope {
            Scope::All => true,
            Scope::Here => cwd.is_some_and(|c| {
                let inner = m.strip_suffix(']').unwrap_or(m).trim_end();
                inner == c
                    || inner
                        .strip_suffix(c)
                        .is_some_and(|pre| pre.ends_with(' ') || pre.ends_with('\t'))
            }),
            Scope::Ok => m.starts_with("[exit 0 ") || m.starts_with("ok "),
        }
    };
    if query.trim().is_empty() {
        return items
            .iter()
            .enumerate()
            .filter_map(|(i, s)| keep(s).then_some(i))
            .collect();
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pat = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut scored: Vec<(usize, u32)> = items
        .iter()
        .enumerate()
        .filter(|(_, s)| keep(s))
        .filter_map(|(i, s)| {
            let (val, _) = split_meta(s, meta);
            pat.score(Utf32Str::new(val, &mut buf), &mut matcher)
                .map(|sc| (i, sc))
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.into_iter().map(|(i, _)| i).collect()
}

/// Streaming picker: reads items as they arrive on `rx` so large lists open immediately.
pub fn interactive_stream(
    rx: Receiver<String>,
    initial: &str,
    height: u16,
    preview_cmd: Option<&str>,
) -> Result<Option<String>> {
    interactive_stream_with_meta(rx, initial, height, preview_cmd, false, None)
}

/// Like [`interactive_stream`], optionally splitting `value<TAB>metadata` rows (`meta = true`)
/// and allowing `Ctrl-R` to cycle between `all`, `here` (matching `cwd`), and `ok` scopes.
pub fn interactive_stream_with_meta(
    rx: Receiver<String>,
    initial: &str,
    height: u16,
    preview_cmd: Option<&str>,
    meta: bool,
    cwd: Option<&str>,
) -> Result<Option<String>> {
    let mut tty = open_tty()?;
    // A pty without a window size reports 0x0.
    let (cols, rows) = terminal::size()
        .ok()
        .filter(|&(c, r)| c > 0 && r > 0)
        .unwrap_or((80, 24));
    let height = height.clamp(3, rows.saturating_sub(1).max(3));
    let list_rows = usize::from(height) - 1;
    let total_cols = usize::from(cols);
    let show_preview = preview_cmd.is_some() && total_cols >= 60;
    let (list_width, preview_width) = if show_preview {
        let lw = (total_cols * 45 / 100).max(16);
        let pw = total_cols.saturating_sub(lw + 4).max(10);
        (lw, pw)
    } else {
        (total_cols.saturating_sub(2).max(4), 0)
    };

    let _guard = RawGuard::new()?;
    // Reserve the region below the cursor, then come back to its top.
    for _ in 0..height {
        tty.write_all(b"\n")?;
    }
    tty.queue(MoveUp(height))?.queue(Hide)?;

    let mut items: Vec<String> = Vec::new();
    let mut stream_open = true;
    while items.len() < 4096 {
        match rx.try_recv() {
            Ok(s) => items.push(s),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                stream_open = false;
                break;
            }
        }
    }

    let mut query = initial.to_string();
    let mut scope = Scope::All;
    let mut ranked = rank_scoped(&items, &query, meta, scope, cwd);
    let (mut sel, mut top) = (0usize, 0usize);
    let mut last_preview_item: Option<String> = None;
    let mut preview_lines: Vec<String> = Vec::new();
    let mut dirty = true;

    let result = loop {
        if dirty {
            sel = sel.min(ranked.len().saturating_sub(1));
            if sel < top {
                top = sel;
            } else if sel >= top + list_rows {
                top = sel + 1 - list_rows;
            }
            if let (true, Some(pcmd)) = (show_preview, preview_cmd) {
                let cur = ranked
                    .get(sel)
                    .map(|&i| split_meta(&items[i], meta).0.to_string());
                if cur != last_preview_item {
                    preview_lines = cur
                        .as_deref()
                        .map(|it| run_preview(pcmd, it, list_rows))
                        .unwrap_or_default();
                    last_preview_item = cur;
                }
            }
            // frame (clamped strictly under `cols` columns so the header never wraps)
            let suffix = if stream_open { "…" } else { "" };
            let cur_meta = if meta {
                ranked
                    .get(sel)
                    .and_then(|&i| split_meta(&items[i], true).1)
                    .unwrap_or("")
            } else {
                ""
            };
            let counts = if meta {
                let base = format!(
                    "  [{}] {}/{}{suffix}",
                    scope.label(),
                    ranked.len(),
                    items.len()
                );
                if cur_meta.is_empty() {
                    base
                } else {
                    let meta_budget = total_cols.saturating_sub(display_width(&base) + 14);
                    if meta_budget >= 8 {
                        format!("{base}  {}", truncate(cur_meta, meta_budget))
                    } else {
                        base
                    }
                }
            } else {
                format!("  {}/{}{suffix}", ranked.len(), items.len())
            };
            let counts = truncate(&counts, total_cols.saturating_sub(3));
            let q_budget = total_cols.saturating_sub(2 + display_width(&counts)).max(1);
            let q_shown = tail_cols(&query, q_budget);
            queue!(
                tty,
                MoveToColumn(0),
                Print(format!("> {q_shown}")),
                SetAttribute(Attribute::Dim),
                Print(&counts),
                SetAttribute(Attribute::Reset),
                Clear(ClearType::UntilNewLine)
            )?;
            for row in 0..list_rows {
                queue!(tty, Print("\r\n"), MoveToColumn(0))?;
                let mut used_cols = 0usize;
                if let Some(&i) = ranked.get(top + row) {
                    let (val, _) = split_meta(&items[i], meta);
                    let text = truncate(val, list_width);
                    let hits = match_positions(&text, &query);
                    let selected = top + row == sel;
                    queue!(tty, Print(if selected { "▌" } else { " " }))?;
                    used_cols += 1;
                    if selected {
                        queue!(tty, SetAttribute(Attribute::Bold))?;
                    }
                    for (n, ch) in text.chars().enumerate() {
                        used_cols += char_width(ch);
                        if hits.contains(&(n as u32)) {
                            queue!(
                                tty,
                                SetAttribute(Attribute::Underlined),
                                Print(ch),
                                SetAttribute(Attribute::NoUnderline)
                            )?;
                        } else {
                            queue!(tty, Print(ch))?;
                        }
                    }
                    queue!(tty, SetAttribute(Attribute::Reset))?;
                }
                if show_preview {
                    let pad = (list_width + 1).saturating_sub(used_cols);
                    if pad > 0 {
                        queue!(tty, Print(" ".repeat(pad)))?;
                    }
                    queue!(
                        tty,
                        SetAttribute(Attribute::Dim),
                        Print(" │ "),
                        SetAttribute(Attribute::Reset)
                    )?;
                    if let Some(pl) = preview_lines.get(row) {
                        queue!(tty, Print(truncate(pl, preview_width)))?;
                    }
                }
                queue!(tty, Clear(ClearType::UntilNewLine))?;
            }
            queue!(tty, MoveUp(height - 1), MoveToColumn(0))?;
            tty.flush()?;
            dirty = false;
        }

        if stream_open {
            let mut got_more = false;
            for _ in 0..2048 {
                match rx.try_recv() {
                    Ok(s) => {
                        items.push(s);
                        got_more = true;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        stream_open = false;
                        dirty = true;
                        break;
                    }
                }
            }
            if got_more {
                ranked = rank_scoped(&items, &query, meta, scope, cwd);
                dirty = true;
            }
            if !event::poll(Duration::from_millis(30))? {
                continue;
            }
        }

        let Event::Key(key) = event::read()? else {
            continue;
        };
        match action(key) {
            Action::Type(c) => {
                query.push(c);
                ranked = rank_scoped(&items, &query, meta, scope, cwd);
                (sel, top) = (0, 0);
                dirty = true;
            }
            Action::Backspace => {
                query.pop();
                ranked = rank_scoped(&items, &query, meta, scope, cwd);
                (sel, top) = (0, 0);
                dirty = true;
            }
            Action::ClearQuery => {
                query.clear();
                ranked = rank_scoped(&items, &query, meta, scope, cwd);
                (sel, top) = (0, 0);
                dirty = true;
            }
            Action::ToggleScope if meta => {
                scope = scope.next(cwd.is_some());
                ranked = rank_scoped(&items, &query, meta, scope, cwd);
                (sel, top) = (0, 0);
                dirty = true;
            }
            Action::ToggleScope => {}
            Action::Up => {
                sel = sel.saturating_sub(1);
                dirty = true;
            }
            Action::Down => {
                sel = (sel + 1).min(ranked.len().saturating_sub(1));
                dirty = true;
            }
            Action::PageUp => {
                sel = sel.saturating_sub(list_rows);
                dirty = true;
            }
            Action::PageDown => {
                sel = (sel + list_rows).min(ranked.len().saturating_sub(1));
                dirty = true;
            }
            Action::Accept => {
                break ranked
                    .get(sel)
                    .map(|&i| split_meta(&items[i], meta).0.to_string());
            }
            Action::Cancel => break None,
            Action::None => {}
        }
    };
    // Wipe the region and give the cursor back.
    for row in 0..height {
        queue!(tty, MoveToColumn(0), Clear(ClearType::CurrentLine))?;
        if row + 1 < height {
            queue!(tty, Print("\r\n"))?;
        }
    }
    queue!(tty, MoveUp(height - 1), MoveToColumn(0), Show)?;
    tty.flush()?;
    Ok(result)
}

/// Arguments of `shellcraft pick`.
#[derive(clap::Args)]
pub struct PickArgs {
    /// Start with this query typed
    #[arg(long)]
    pub query: Option<String>,
    /// Do not open the picker: print the lines matching this query, best first
    #[arg(long)]
    pub filter: Option<String>,
    /// Rows used by the inline list
    #[arg(long, default_value_t = 12)]
    pub height: u16,
    /// With --filter: maximum lines printed (0 = all)
    #[arg(short = 'n', long, default_value_t = 0)]
    pub limit: usize,
    /// Shell command to preview the highlighted item (`{}` is replaced with the quoted item)
    #[arg(long)]
    pub preview: Option<String>,
    /// Split `value<TAB>metadata` rows, show metadata in the header, and allow Ctrl-R scope toggle
    #[arg(long)]
    pub meta: bool,
    /// Directory for the `here` scope when `--meta` is enabled
    #[arg(long)]
    pub cwd: Option<String>,
}

pub fn run(args: PickArgs) -> Result<()> {
    let PickArgs {
        query,
        filter,
        height,
        limit,
        preview,
        meta,
        cwd,
    } = args;
    if let Some(q) = filter {
        let items: Vec<String> = io::stdin()
            .lock()
            .lines()
            .collect::<io::Result<Vec<_>>>()
            .context("reading candidates from stdin")?
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect();
        let mut out = io::stdout().lock();
        for i in rank_scoped(&items, &q, meta, Scope::All, cwd.as_deref())
            .into_iter()
            .take(if limit == 0 { usize::MAX } else { limit })
        {
            writeln!(out, "{}", split_meta(&items[i], meta).0)?;
        }
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if !line.is_empty() && tx.send(line).is_err() {
                break;
            }
        }
    });
    match interactive_stream_with_meta(
        rx,
        query.as_deref().unwrap_or(""),
        height,
        preview.as_deref(),
        meta,
        cwd.as_deref(),
    )? {
        Some(choice) => {
            println!("{choice}");
            Ok(())
        }
        None => bail!("cancelled"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn meta_scope_filters_here_and_ok() {
        let list = items(&[
            "cargo test\t[exit 1 · 120ms · /proj/a]",
            "cargo build\t[exit 0 · 50ms · /proj/a]",
            "ls -la\t[exit 0 · 5ms · /proj/b]",
        ]);
        assert_eq!(
            rank_scoped(&list, "", true, Scope::Here, Some("/proj/a")),
            vec![0, 1]
        );
        assert_eq!(
            rank_scoped(&list, "", true, Scope::Ok, Some("/proj/a")),
            vec![1, 2]
        );
        assert_eq!(split_meta(&list[0], true).0, "cargo test");
    }

    #[test]
    fn ranks_fuzzy_matches_best_first() {
        let all = items(&[
            "src/main.rs",
            "README.md",
            "src/cli/main_menu.rs",
            "Cargo.toml",
        ]);
        let hits = rank(&all, "main");
        assert_eq!(hits[0], 0, "shorter, tighter match first");
        assert!(hits.contains(&2) && !hits.contains(&1));
        assert_eq!(rank(&all, "").len(), 4);
        assert_eq!(rank(&all, "zzzz"), Vec::<usize>::new());
        assert_eq!(rank(&all, "cgt")[0], 3, "fuzzy subsequence");
    }

    #[test]
    fn smart_case_and_stable_ties() {
        let all = items(&["apple", "Apple", "banana apple"]);
        assert_eq!(
            rank(&all, "Apple"),
            vec![1],
            "uppercase query is case sensitive"
        );
        assert_eq!(rank(&all, "apple")[..2], [0, 1], "ties keep input order");
    }

    #[test]
    fn highlights_matched_chars() {
        let pos = match_positions("src/main.rs", "mn");
        assert_eq!(pos.len(), 2);
        assert!(match_positions("abc", "").is_empty());
    }

    #[test]
    fn keys_map_to_actions() {
        let key = |code, m| KeyEvent::new(code, m);
        assert_eq!(
            action(key(KeyCode::Char('a'), KeyModifiers::NONE)),
            Action::Type('a')
        );
        assert_eq!(
            action(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Action::Cancel
        );
        assert_eq!(
            action(key(KeyCode::Char('n'), KeyModifiers::CONTROL)),
            Action::Down
        );
        assert_eq!(
            action(key(KeyCode::Esc, KeyModifiers::NONE)),
            Action::Cancel
        );
        assert_eq!(
            action(key(KeyCode::Enter, KeyModifiers::NONE)),
            Action::Accept
        );
        assert_eq!(
            action(key(KeyCode::Char('x'), KeyModifiers::CONTROL)),
            Action::None
        );
    }

    #[test]
    fn truncates_by_display_columns_and_sanitises_tabs() {
        // Each CJK ideograph takes 2 terminal columns.
        assert_eq!(truncate("日本語テスト", 5), "日本");
        assert_eq!(truncate("a\tb\nc", 10), "a b c");
        assert_eq!(tail_cols("abcdefgh", 5), "…efgh");
        assert_eq!(tail_cols("日本語テスト", 5), "…スト");
        assert_eq!(tail_cols("short", 10), "short");
    }
}
