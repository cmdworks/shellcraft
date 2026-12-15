//! Colour roles for the shells' own syntax highlighting, taken from the theme palette.

use serde::Serialize;
use shellcraft_core::theme::Palette;

/// One colour as the shells want it.
#[derive(Serialize)]
pub(crate) struct Role {
    /// SGR parameters, e.g. `38;5;110` (PowerShell).
    pub sgr: String,
    /// A fish colour: a name or `rrggbb`.
    pub fish: String,
    /// A zsh `region_highlight` colour: a name (`green`), palette index (`110`, `8`), or `#rrggbb`.
    pub zsh: String,
}

/// Roles used by `fish_color_*`, PSReadLine and zsh `region_highlight`.
#[derive(Serialize)]
pub(crate) struct Highlight {
    pub command: Role,
    pub error: Role,
    pub param: Role,
    pub quote: Role,
    pub operator: Role,
    pub comment: Role,
    pub redirection: Role,
    pub variable: Role,
}

fn role(sgr: &str) -> Role {
    Role {
        sgr: sgr.to_string(),
        fish: fish_color(sgr),
        zsh: zsh_color(sgr),
    }
}

pub(crate) fn highlight(p: &Palette) -> Highlight {
    Highlight {
        command: role(p.ok),
        error: role(p.err),
        param: role(p.version),
        quote: role(p.duration),
        operator: role(p.dir),
        comment: role(p.dim),
        redirection: role(p.tool),
        variable: role(p.git),
    }
}

const NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

fn parse_rgb(sgr: &str) -> Option<(u8, u8, u8)> {
    let rest = sgr.strip_prefix("38;2;")?;
    let mut it = rest.split(';');
    let (r, g, b) = (
        it.next()?.parse::<u8>().ok()?,
        it.next()?.parse::<u8>().ok()?,
        it.next()?.parse::<u8>().ok()?,
    );
    it.next().is_none().then_some((r, g, b))
}

fn parse_idx(sgr: &str) -> Option<u8> {
    match sgr.strip_prefix("38;5;") {
        Some(n) => n.parse::<u8>().ok(),
        None => sgr.parse::<u8>().ok().and_then(|c| match c {
            30..=37 => Some(c - 30),
            90..=97 => Some(c - 90 + 8),
            _ => None,
        }),
    }
}

/// fish colour for SGR parameters `30..37`, `90..97`, `38;5;N` or `38;2;R;G;B`.
pub(crate) fn fish_color(sgr: &str) -> String {
    if let Some((r, g, b)) = parse_rgb(sgr) {
        return format!("{r:02x}{g:02x}{b:02x}");
    }
    match parse_idx(sgr) {
        Some(n @ 0..=7) => NAMES[n as usize].to_string(),
        Some(n @ 8..=15) => format!("br{}", NAMES[n as usize - 8]),
        Some(n @ 16..=231) => {
            let v = n - 16;
            let level = |l: u8| if l == 0 { 0 } else { 55 + 40 * l };
            format!(
                "{:02x}{:02x}{:02x}",
                level(v / 36),
                level(v / 6 % 6),
                level(v % 6)
            )
        }
        Some(n) => {
            let g = 8 + 10 * (n - 232);
            format!("{g:02x}{g:02x}{g:02x}")
        }
        None => "normal".to_string(),
    }
}

/// zsh `region_highlight` `fg=` value for `30..37`, `90..97`, `38;5;N` or `38;2;R;G;B`.
pub(crate) fn zsh_color(sgr: &str) -> String {
    if let Some((r, g, b)) = parse_rgb(sgr) {
        return format!("#{r:02x}{g:02x}{b:02x}");
    }
    match parse_idx(sgr) {
        Some(n @ 0..=7) => NAMES[n as usize].to_string(),
        Some(n) => n.to_string(),
        None => "default".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_sgr_to_fish_and_zsh() {
        assert_eq!(fish_color("34"), "blue");
        assert_eq!(fish_color("94"), "brblue");
        assert_eq!(fish_color("90"), "brblack");
        assert_eq!(fish_color("38;5;110"), "87afd7");
        assert_eq!(fish_color("38;5;245"), "8a8a8a");
        assert_eq!(fish_color("38;2;136;192;208"), "88c0d0");
        assert_eq!(fish_color("1;31"), "normal");

        assert_eq!(zsh_color("32"), "green");
        assert_eq!(zsh_color("90"), "8");
        assert_eq!(zsh_color("38;5;110"), "110");
        assert_eq!(zsh_color("38;2;136;192;208"), "#88c0d0");
        assert_eq!(zsh_color("1;31"), "default");
    }
}
