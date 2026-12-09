//! What a README says about the project's own future.

use crate::name::{Name, links};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The sentence that gave it away, shortened.
    pub quote: String,
    /// Repositories it sends people to. Empty when it only says goodbye.
    pub moved_to: Vec<Name>,
    /// It sends people to somewhere that is not on GitHub.
    pub moved_away: bool,
}

const STOPPED: &[&str] = &[
    "no longer be maintain",
    "no longer maintaining",
    "is sunsetting",
    "being sunset",
    "been sunset",
    "maintainer stepping down",
    "stepping down as maintainer",
    "passively maintained",
    "passively-maintained",
    "unmaintained",
    "no longer maintained",
    "no longer actively maintained",
    "no longer being maintained",
    "no longer being actively",
    "no longer under active",
    "no longer developed",
    "no longer supported",
    "not maintained",
    "not actively maintained",
    "not being maintained",
    "unable to maintain",
    "looking for maintainer",
    "looking for a maintainer",
    "looking for new maintainer",
    "looking for a new maintainer",
    "maintainer wanted",
    "maintainers wanted",
    "project is deprecated",
    "repository is deprecated",
    "repo is deprecated",
    "package is deprecated",
    "library is deprecated",
    "crate is deprecated",
    "project has been deprecated",
    "repository has been deprecated",
    "library has been deprecated",
    "package has been deprecated",
    "in maintenance mode",
    "been discontinued",
    "is discontinued",
    "is abandoned",
];

/// Enough on their own, next to a link.
const MOVED: &[&str] = &[
    "project has moved",
    "project moved to",
    "repository has moved",
    "repository moved to",
    "repo has moved",
    "repo moved to",
    "development has moved",
    "development moved to",
    "development continues",
    "development is continued",
    "has moved to",
    "superseded by",
    "succeeded by",
    "new home",
];

/// Enough only together with a word from `STOPPED`.
const INSTEAD: &[&str] = &[
    "instead",
    "in favor of",
    "in favour of",
    "please use",
    "replaced by",
    "successor",
    "continued",
    "maintained fork",
    "new version available",
];

/// Here the project talks about another one.
const ABOUT_OTHERS: &[&str] = &[
    "fork of",
    "alternative to",
    "replacement for",
    "replaces the",
    "successor to",
    "successor of",
];

/// Notices stand near the top. Further down, "no longer supported" is about
/// an option or an old version.
const BLOCKS: usize = 14;

pub fn find(readme: &str, own: &Name) -> Option<Notice> {
    let blocks = blocks(readme);
    let mut best: Option<Notice> = None;
    for block in blocks.iter().take(BLOCKS) {
        let plain = simplify(block);
        let has = |words: &[&str]| words.iter().any(|word| plain.contains(word));
        if has(ABOUT_OTHERS) {
            continue;
        }
        let stopped = has(STOPPED);
        let moved = has(MOVED) || (stopped && has(INSTEAD));
        if !stopped && !moved {
            continue;
        }
        let mut moved_to = Vec::new();
        let mut moved_away = false;
        if moved {
            moved_to = links(block);
            moved_to.retain(|name| name != own);
            moved_away = moved_to.is_empty()
                && has(MOVED)
                && block.contains("://")
                && links(block).is_empty();
        }
        // "Moved" without saying where is too thin to repeat.
        if !stopped && moved_to.is_empty() && !moved_away {
            continue;
        }
        let notice = Notice {
            quote: quote(block),
            moved_to,
            moved_away,
        };
        let says_where = |n: &Notice| !n.moved_to.is_empty() || n.moved_away;
        if best
            .as_ref()
            .is_none_or(|b| !says_where(b) && says_where(&notice))
        {
            best = Some(notice);
        }
    }
    best
}

/// Paragraphs, each with the heading above it. Code is left out.
fn blocks(readme: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = String::new();
    let mut is_code = false;
    let mut only_heading = false;
    for line in readme.lines().take(400) {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            is_code = !is_code;
            continue;
        }
        if is_code {
            continue;
        }
        let is_heading = line.starts_with('#');
        if (line.is_empty() && !only_heading) || is_heading {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
            only_heading = is_heading;
        } else if !line.is_empty() {
            only_heading = false;
        }
        if !line.is_empty() {
            if !current.is_empty() {
                current.push('\n');
            }
            current.push_str(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

/// Lower case, single spaces, no Markdown marks.
fn simplify(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| match c {
            '*' | '_' | '`' | '#' | '>' | '[' | ']' | '\n' => ' ',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn quote(block: &str) -> String {
    let text: String = block
        .lines()
        .map(|line| line.trim_start_matches(['#', '>', ' ', '*', '-']))
        .collect::<Vec<_>>()
        .join(" ");
    let text = text.replace(['*', '`'], "");
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    shorten(&words, 160)
}

pub fn shorten(text: &str, length: usize) -> String {
    if text.chars().count() <= length {
        return text.into();
    }
    let cut: String = text.chars().take(length).collect();
    let cut = cut
        .rsplit_once(' ')
        .map_or(cut.as_str(), |(start, _)| start);
    format!("{cut}...")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Name {
        Name::parse("me/tool").unwrap()
    }

    fn read(text: &str) -> Option<(Vec<String>, bool)> {
        let notice = find(text, &own())?;
        let names = notice.moved_to.iter().map(Name::to_string).collect();
        Some((names, notice.moved_away))
    }

    #[test]
    fn goodbye_without_a_successor() {
        let librespot = "# librespot\n*librespot* is a library.\n\n# Unmaintained\n\
            Unfortunately I am unable to maintain librespot anymore. Feel free to fork it.\n";
        assert_eq!(read(librespot), Some((vec![], false)));
        let quote = find(librespot, &own()).unwrap().quote;
        assert!(
            quote.starts_with("Unmaintained Unfortunately I am"),
            "{quote}"
        );
        assert!(read("# x\n\n**This project is no longer\nmaintained.**").is_some());
        assert!(read("## Maintainers wanted\n\nWrite to me.").is_some());
    }

    /// From the READMEs of OrbTk, conrod, gfx, Cleave.js and nphysics.
    #[test]
    fn real_goodbyes() {
        for text in [
            "## OrbTk is Sunsetting\n\nIt is with great sadness that I announce this.",
            "# NOTICE: Original maintainer stepping down\n\nThanks.",
            "I'll no longer be maintaining conrod for the reasons discussed",
        ] {
            assert_eq!(read(text), Some((vec![], false)), "{text}");
        }
        let gfx = "## gfx-hal deprecation

As of v0.9, gfx-hal is now in maintenance mode. It was                    mainly driven by [wgpu](https://github.com/gfx-rs/wgpu).";
        assert_eq!(read(gfx), Some((vec![], false)));
        let cleave = "Kindly note that this library has been deprecated. Please explore the new                       version available at: [cleave-zen](https://github.com/nosir/cleave-zen).";
        assert_eq!(read(cleave), Some((vec!["nosir/cleave-zen".into()], false)));
        let nphysics = "**This crate is now passively-maintained. It is being superseded by \
                        the [Rapier](https://rapier.rs) project.**";
        assert_eq!(read(nphysics), Some((vec![], true)));
    }

    #[test]
    fn says_where_it_went() {
        let to = |name: &str| Some((vec![name.to_string()], false));
        assert_eq!(
            read("> Development has moved to https://github.com/a/b."),
            to("a/b")
        );
        assert_eq!(
            read("DEPRECATED. This project is deprecated, please use [b](https://github.com/a/b)"),
            to("a/b")
        );
        assert_eq!(
            read("Unmaintained.\n\nThis repository has moved to https://github.com/a/b"),
            to("a/b")
        );
        assert_eq!(
            read("This project has moved to https://codeberg.org/a/b"),
            Some((vec![], true))
        );
    }

    #[test]
    fn other_uses_of_the_same_words() {
        for text in [
            "# tool\n\nA fast tool.",
            "A maintained fork of the unmaintained [x](https://github.com/a/x).",
            "An alternative to x, which is no longer maintained: https://github.com/a/x",
            "```\nthis project is no longer maintained\n```",
            "This project has moved fast.",
            "The settings were moved to https://github.com/a/docs",
            "This project has moved to https://github.com/me/tool",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        let deep = format!("{}Python 2 is no longer supported.", "Text.\n\n".repeat(20));
        assert_eq!(read(&deep), None);
    }

    /// A dependency's state with a link must not look like a successor.
    #[test]
    fn a_link_alone_is_not_a_move() {
        let text = "This project is no longer maintained. Thanks to https://github.com/a/helper";
        assert_eq!(read(text), Some((vec![], false)));
    }
}
