//! The colours of the full-screen view. Projects glow while people work on
//! them and cool down when they stop, so every theme has a cold and a hot end.

use crate::kinds;
use crate::view::Role;
use ratatui::style::{Color, Modifier, Style};

pub struct Theme {
    pub name: &'static str,
    /// Without one, the terminal's own background stays.
    back: Option<u32>,
    text: u32,
    strong: u32,
    quiet: u32,
    /// Behind the selected line and the keys.
    pub chosen: u32,
    line: u32,
    accent: u32,
    good: u32,
    warn: u32,
    bad: u32,
    link: u32,
    /// Ash, embers and flame.
    cold: u32,
    warm: u32,
    hot: u32,
}

/// The last one uses the sixteen colours of the terminal itself.
pub const THEMES: [Theme; 6] = [
    Theme {
        name: "ember",
        back: Some(0x131211),
        text: 0xddd8d0,
        strong: 0xffffff,
        quiet: 0x98928a,
        chosen: 0x33291f,
        line: 0x574a3e,
        accent: 0xffa04d,
        good: 0x93d977,
        warn: 0xffd05c,
        bad: 0xff7b6b,
        link: 0x7fbcf5,
        cold: 0x5f6066,
        warm: 0xd8432b,
        hot: 0xffc44d,
    },
    Theme {
        name: "tide",
        back: Some(0x0b1620),
        text: 0xcadbe6,
        strong: 0xffffff,
        quiet: 0x8199aa,
        chosen: 0x15303f,
        line: 0x2c5266,
        accent: 0x4fe0d8,
        good: 0x7be59b,
        warn: 0xf5cf6b,
        bad: 0xff8a86,
        link: 0x84b9ff,
        cold: 0x4a6070,
        warm: 0x2f86d6,
        hot: 0x6ff5dc,
    },
    Theme {
        name: "phosphor",
        back: Some(0x07110a),
        text: 0xb6efbd,
        strong: 0xf0fff0,
        quiet: 0x6fa97a,
        chosen: 0x12331b,
        line: 0x1f5a2f,
        accent: 0x45f56b,
        good: 0xa6f55f,
        warn: 0xf2e35c,
        bad: 0xff8a70,
        link: 0x6fdcf0,
        cold: 0x37573f,
        warm: 0x1f9c46,
        hot: 0xb4ff6a,
    },
    Theme {
        name: "orchid",
        back: Some(0x15101f),
        text: 0xdcd3ea,
        strong: 0xffffff,
        quiet: 0x9c8eb4,
        chosen: 0x32224c,
        line: 0x523c78,
        accent: 0xd68bff,
        good: 0xa4dc5c,
        warn: 0xffc460,
        bad: 0xff7d9c,
        link: 0x8db8ff,
        cold: 0x625a78,
        warm: 0x9a3fd0,
        hot: 0xff9bd2,
    },
    Theme {
        name: "paper",
        back: Some(0xfbfaf6),
        text: 0x33312e,
        strong: 0x000000,
        quiet: 0x5f5c57,
        chosen: 0xeadfca,
        line: 0xcdc3b0,
        accent: 0xa33c06,
        good: 0x1d6a33,
        warn: 0x7d5000,
        bad: 0xb0251c,
        link: 0x1b5ca6,
        cold: 0xb5b1a8,
        warm: 0xdd8b34,
        hot: 0xb8300a,
    },
    Theme {
        name: "terminal",
        back: None,
        text: 0,
        strong: 0,
        quiet: 0,
        chosen: 0,
        line: 0,
        accent: 0,
        good: 0,
        warn: 0,
        bad: 0,
        link: 0,
        cold: 0,
        warm: 0,
        hot: 0,
    },
];

pub const TERMINAL: usize = THEMES.len() - 1;

fn rgb(color: u32) -> Color {
    let [_, red, green, blue] = color.to_be_bytes();
    Color::Rgb(red, green, blue)
}

/// `part` of `of` from one colour to another.
fn between(from: u32, to: u32, part: u32, of: u32) -> u32 {
    let mixed = |shift: u32| {
        let (from, to) = (from >> shift & 0xff, to >> shift & 0xff);
        ((from * (of - part) + to * part) / of) << shift
    };
    mixed(16) | mixed(8) | mixed(0)
}

/// The nearest of the 256 colours, for terminals without all of them.
pub fn nearest(color: Color) -> Color {
    let Color::Rgb(red, green, blue) = color else {
        return color;
    };
    const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let wanted = [i32::from(red), i32::from(green), i32::from(blue)];
    let level = |c: i32| (0..6).min_by_key(|i| (LEVELS[*i] - c).abs()).unwrap_or(0);
    let cube = wanted.map(level);
    let grey = ((wanted.iter().sum::<i32>() / 3 - 3) / 10).clamp(0, 23);
    let away = |found: [i32; 3]| -> i32 {
        let parts = found.iter().zip(wanted);
        parts.map(|(a, b)| (a - b) * (a - b)).sum()
    };
    let index = if away([8 + 10 * grey; 3]) < away(cube.map(|i| LEVELS[i])) {
        232 + grey as usize
    } else {
        16 + 36 * cube[0] + 6 * cube[1] + cube[2]
    };
    Color::Indexed(index as u8)
}

impl Theme {
    fn is_terminal(&self) -> bool {
        self.back.is_none()
    }

    /// For the whole window.
    pub fn base(&self) -> Style {
        match self.back {
            Some(back) => Style::new().bg(rgb(back)).fg(rgb(self.text)),
            None => Style::new(),
        }
    }

    /// From 0, ash, over 50, embers, to 100, flame.
    pub fn heat(&self, heat: u32) -> Style {
        if self.is_terminal() {
            let color = [Color::DarkGray, Color::LightRed, Color::LightYellow];
            return Style::new().fg(color[(heat.min(100) / 34) as usize]);
        }
        let color = match heat {
            0..50 => between(self.cold, self.warm, heat, 50),
            _ => between(self.warm, self.hot, heat.min(100) - 50, 50),
        };
        Style::new().fg(rgb(color))
    }

    pub fn border(&self, is_active: bool) -> Style {
        match (self.is_terminal(), is_active) {
            (true, true) => Style::new().fg(Color::LightGreen),
            (true, false) => Style::new().add_modifier(Modifier::DIM),
            (false, true) => Style::new().fg(rgb(self.accent)),
            (false, false) => Style::new().fg(rgb(self.line)),
        }
    }

    /// Behind the selected line.
    pub fn selected(&self) -> Style {
        if self.is_terminal() {
            Style::new()
        } else {
            Style::new().bg(rgb(self.chosen))
        }
    }

    pub fn style(&self, role: Role) -> Style {
        let new = Style::new();
        if self.is_terminal() {
            return match role {
                Role::Plain => new,
                Role::Strong => new.add_modifier(Modifier::BOLD),
                Role::Quiet => new.add_modifier(Modifier::DIM),
                Role::Good => new.fg(Color::LightGreen),
                Role::Warn => new.fg(Color::LightYellow),
                Role::Bad => new.fg(Color::LightRed),
                Role::Accent => new.fg(Color::LightCyan),
                Role::Link => new.fg(Color::LightBlue),
                Role::Heat(0) => new.add_modifier(Modifier::DIM),
                Role::Heat(step) => self.heat(u32::from(step) * 100 / 8),
                Role::Badge(verdict) => self
                    .style(crate::view::role_of(verdict))
                    .add_modifier(Modifier::REVERSED | Modifier::BOLD),
            };
        }
        match role {
            Role::Plain => new.fg(rgb(self.text)),
            Role::Strong => new.fg(rgb(self.strong)).add_modifier(Modifier::BOLD),
            Role::Quiet => new.fg(rgb(self.quiet)),
            Role::Good => new.fg(rgb(self.good)),
            Role::Warn => new.fg(rgb(self.warn)),
            Role::Bad => new.fg(rgb(self.bad)),
            Role::Accent => new.fg(rgb(self.accent)),
            Role::Link => new.fg(rgb(self.link)),
            Role::Heat(step) => self.heat(u32::from(step) * 100 / 8),
            Role::Badge(verdict) => {
                let color = self.style(crate::view::role_of(verdict)).fg;
                let new = new
                    .fg(rgb(self.back.unwrap_or(0)))
                    .add_modifier(Modifier::BOLD);
                color.map_or(new, |color| new.bg(color))
            }
        }
    }
}

/// What the full-screen view begins with.
pub struct Start {
    pub theme: usize,
    pub has_color: bool,
    pub has_all_colors: bool,
}

/// `REVIVABLE_THEME`, or the one chosen last time. Either is a wish for this
/// program, so it counts for more than `NO_COLOR`, which is one for all.
pub fn start() -> Start {
    let saved = kinds::folder().and_then(|f| std::fs::read_to_string(f.join("theme")).ok());
    choose(|name| std::env::var(name).ok(), saved.as_deref())
}

fn choose(set: impl Fn(&str) -> Option<String>, saved: Option<&str>) -> Start {
    let set = |name: &str| set(name).filter(|value| !value.is_empty());
    let place = |name: &str| THEMES.iter().position(|theme| theme.name == name.trim());
    let named = set("REVIVABLE_THEME").and_then(|name| place(&name));
    let wanted = named.or_else(|| saved.and_then(place));
    let has_all_colors = set("COLORTERM").is_some_and(|v| v == "truecolor" || v == "24bit")
        || set("WT_SESSION").is_some();
    let has_many = has_all_colors || set("TERM").is_some_and(|term| term.contains("256color"));
    Start {
        theme: wanted.unwrap_or(if has_many { 0 } else { TERMINAL }),
        has_color: wanted.is_some() || set("NO_COLOR").is_none(),
        has_all_colors,
    }
}

/// Not worth a message when it fails: the theme still changed.
pub fn remember(theme: usize) {
    if let Some(folder) = kinds::folder() {
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(folder.join("theme"), THEMES[theme].name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2: relative luminance and contrast.
    fn contrast(a: u32, b: u32) -> f64 {
        let light = |color: u32| {
            let part = |shift: u32| {
                let c = f64::from(color >> shift & 0xff) / 255.0;
                if c <= 0.03928 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_text_can_be_read() {
        for theme in THEMES.iter().filter(|theme| !theme.is_terminal()) {
            for behind in [theme.back.unwrap(), theme.chosen] {
                for text in [
                    theme.text,
                    theme.strong,
                    theme.quiet,
                    theme.accent,
                    theme.good,
                    theme.warn,
                    theme.bad,
                    theme.link,
                ] {
                    let found = contrast(text, behind);
                    let least = 4.5;
                    assert!(
                        found >= least,
                        "{} {text:06x} on {behind:06x}: {found:.2}",
                        theme.name
                    );
                }
            }
        }
    }

    #[test]
    fn mixes_and_rounds_colours() {
        assert_eq!(between(0x102030, 0xffffff, 0, 50), 0x102030);
        assert_eq!(between(0x102030, 0xff00ff, 50, 50), 0xff00ff);
        assert_eq!(nearest(Color::Rgb(255, 0, 0)), Color::Indexed(196));
        assert_eq!(nearest(Color::Rgb(18, 18, 18)), Color::Indexed(233));
        assert_eq!(nearest(Color::Rgb(0, 0, 0)), Color::Indexed(16));
        assert_eq!(nearest(Color::Rgb(255, 255, 255)), Color::Indexed(231));
        assert_eq!(nearest(Color::LightRed), Color::LightRed);
    }

    #[test]
    fn a_chosen_theme_beats_no_color() {
        let start = |env: &[(&str, &str)], saved: Option<&str>| {
            let get = |name: &str| {
                let found = env.iter().find(|(known, _)| *known == name);
                found.map(|(_, value)| value.to_string())
            };
            let start = choose(get, saved);
            (
                THEMES[start.theme].name,
                start.has_color,
                start.has_all_colors,
            )
        };
        let windows = ("WT_SESSION", "x");
        assert_eq!(start(&[windows], None), ("ember", true, true));
        assert!(!start(&[windows, ("NO_COLOR", "1")], None).1);
        assert_eq!(
            start(&[windows, ("NO_COLOR", "1")], Some("tide\n")),
            ("tide", true, true)
        );
        assert_eq!(
            start(&[("REVIVABLE_THEME", "paper")], Some("tide")).0,
            "paper"
        );
        assert_eq!(
            start(&[("TERM", "xterm-256color")], None),
            ("ember", true, false)
        );
        assert_eq!(start(&[], Some("gone")), ("terminal", true, false));
    }
}
