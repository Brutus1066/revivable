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
    cold: u32,
    hot: u32,
}

/// The last one uses the sixteen colours of the terminal itself.
pub const THEMES: [Theme; 4] = [
    Theme {
        name: "ember",
        back: Some(0x141516),
        text: 0xd6d4d0,
        strong: 0xffffff,
        quiet: 0x949390,
        chosen: 0x2b2c2e,
        line: 0x454648,
        accent: 0xffa15f,
        good: 0x8cd38a,
        warn: 0xefc65d,
        bad: 0xf27e72,
        link: 0x86b8ea,
        cold: 0x5c5f64,
        hot: 0xffa84d,
    },
    Theme {
        name: "tide",
        back: Some(0x0e161c),
        text: 0xcbd7de,
        strong: 0xffffff,
        quiet: 0x8698a3,
        chosen: 0x1b2a34,
        line: 0x334550,
        accent: 0x62d0cf,
        good: 0x7fd69b,
        warn: 0xe9c46a,
        bad: 0xf18580,
        link: 0x85b6ff,
        cold: 0x485c68,
        hot: 0x6fe6d8,
    },
    Theme {
        name: "paper",
        back: Some(0xfafaf8),
        text: 0x343433,
        strong: 0x000000,
        quiet: 0x5f5f5d,
        chosen: 0xe6e7e4,
        line: 0xc4c5c2,
        accent: 0xa3450a,
        good: 0x1e6d35,
        warn: 0x805400,
        bad: 0xb0251c,
        link: 0x1b5ca6,
        cold: 0xb2b3b0,
        hot: 0xc7520b,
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
        hot: 0,
    },
];

pub const TERMINAL: usize = THEMES.len() - 1;

fn rgb(color: u32) -> Color {
    let [_, red, green, blue] = color.to_be_bytes();
    Color::Rgb(red, green, blue)
}

/// `step` of 8 from the cold colour to the hot one.
fn between(cold: u32, hot: u32, step: u8) -> Color {
    let part = |shift: u32| {
        let (from, to) = (cold >> shift & 0xff, hot >> shift & 0xff);
        let step = u32::from(step.min(8));
        ((from * (8 - step) + to * step) / 8) as u8
    };
    Color::Rgb(part(16), part(8), part(0))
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
                Role::Heat(_) => new.fg(Color::LightYellow),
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
            Role::Heat(step) => new.fg(between(self.cold, self.hot, step)),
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

/// The one chosen last time, or `REVIVABLE_THEME`. Without 24-bit colour, the
/// terminal's own.
pub fn first() -> usize {
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let place = |name: &str| THEMES.iter().position(|theme| theme.name == name.trim());
    if let Some(theme) = set("REVIVABLE_THEME").and_then(|name| place(&name)) {
        return theme;
    }
    let has_all = set("COLORTERM").is_some_and(|value| value == "truecolor" || value == "24bit")
        || set("WT_SESSION").is_some();
    if !has_all {
        return TERMINAL;
    }
    kinds::folder()
        .and_then(|folder| std::fs::read_to_string(folder.join("theme")).ok())
        .and_then(|name| place(&name))
        .unwrap_or(0)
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
        assert_eq!(between(0, 0xffffff, 8), Color::Rgb(255, 255, 255));
        assert_eq!(between(0x102030, 0, 0), Color::Rgb(16, 32, 48));
    }
}
