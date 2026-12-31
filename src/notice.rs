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

const ASKS: &[&str] = &[
    "looking for",
    "seeking",
    "searching for",
    "in search of",
    "in need of",
    "project needs",
    "repo needs",
    "repository needs",
    "library needs",
    "package needs",
    "needs a new",
    "need a new",
    "needs new",
    "need new",
];
const ASKS_AFTER: &[&str] = &["wanted", "needed"];
const AFTER_MAINTAINER: &[&str] = &[
    "to", "for", "who", "that", "with", "or", "and", "of", "on", "in", "as", "so", "because",
    "since",
];
const REFUSALS: &[&str] = &[
    "not looking",
    "not currently looking",
    "not actively looking",
    "no longer looking",
    "not seeking",
    "no longer seeking",
    "maintainer found",
    "maintainers found",
];

/// Does this sentence ask for a maintainer?
pub fn asks(sentence: &str) -> bool {
    let plain = simplify(sentence);
    if REFUSALS.iter().any(|no| plain.contains(no)) {
        return false;
    }
    // Not the cat "up for adoption in San Francisco".
    if let Some((_, after)) = plain.split_once("up for adoption")
        && !after.trim_start().starts_with(char::is_alphanumeric)
    {
        return true;
    }
    let is_maintainer = |word: &str| {
        matches!(
            word,
            "maintainer" | "maintainers" | "co-maintainer" | "co-maintainers" | "comaintainers"
        )
    };
    // "needs a maintainer call" and "looking for maintainer feedback" ask for
    // something else.
    let ends_there = |rest: &str| {
        let rest = rest.trim_start();
        let next = rest.split_whitespace().next().unwrap_or("");
        !rest.starts_with(char::is_alphanumeric) || AFTER_MAINTAINER.contains(&next)
    };
    // "looking for a new, active maintainer": a few words may stand between.
    let before = ASKS.iter().any(|ask| {
        plain.match_indices(ask).any(|(at, _)| {
            let mut rest = &plain[at + ask.len()..];
            for _ in 0..6 {
                rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
                let is_word = |c: char| c.is_alphanumeric() || c == '-';
                let end = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
                if is_maintainer(&rest[..end]) {
                    return ends_there(&rest[end..]);
                }
                if matches!(&rest[..end], "the" | "from" | "by" | "to" | "who" | "with") {
                    return false;
                }
                rest = &rest[end..];
            }
            false
        })
    });
    let words: Vec<&str> = plain
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .collect();
    let after = words.iter().enumerate().any(|(i, word)| {
        let next = words.get(i + 1).copied().unwrap_or("");
        let next = if matches!(next, "is" | "are") {
            words.get(i + 2).copied().unwrap_or("")
        } else {
            next
        };
        is_maintainer(word) && ASKS_AFTER.contains(&next)
    });
    before || after
}

/// The sentence near the top of a text in which it asks for a maintainer.
pub fn find_ask(text: &str) -> Option<String> {
    let mut in_picture = None;
    for block in blocks(text).iter().take(BLOCKS) {
        let plain = simplify(block);
        if !asks(block) || ABOUT_OTHERS.iter().any(|word| plain.contains(word)) {
            continue;
        }
        // A heading that asks says it best.
        let first = block.lines().next().unwrap_or("");
        let first = if first.starts_with('#') {
            tidy(first)
        } else {
            String::new()
        };
        if asks(&first) {
            return Some(shorten(first.trim_end_matches(':'), 160));
        }
        let text = tidy(block);
        let sentence = sentences(&text).into_iter().find(|sentence| asks(sentence));
        if let Some(sentence) = sentence.or_else(|| asks(&text).then_some(&text)) {
            return Some(shorten(&from_the_request(sentence), 160));
        }
        // A badge. Further down there may be a sentence that says more.
        let mut names = block
            .split("![")
            .skip(1)
            .filter_map(|p| p.split(']').next());
        in_picture = in_picture.or_else(|| names.find(|name| asks(name)).map(tidy));
    }
    in_picture
}

/// Lists show about this many letters of a quote.
const SEEN: usize = 100;

/// Leaves out the start of a sentence that would hide the request behind it.
fn from_the_request(sentence: &str) -> String {
    let shows_it = |text: &str| asks(&shorten(text, SEEN));
    if shows_it(sentence) {
        return sentence.into();
    }
    let after = |marks: &[&str]| {
        let mut starts: Vec<usize> = marks
            .iter()
            .flat_map(|mark| sentence.match_indices(mark))
            .map(|(at, mark)| at + mark.len())
            .collect();
        starts.sort_unstable();
        starts.into_iter().find(|at| shows_it(&sentence[*at..]))
    };
    // Where a new thought begins, or else at any word.
    match after(&["; ", ": ", " (", " - ", ", "]).or_else(|| after(&[" "])) {
        Some(at) => format!("...{}", &sentence[at..]),
        None => sentence.into(),
    }
}

/// Ends only before a space, not inside an address.
fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    for (at, end) in text.match_indices(['.', '!', '?']) {
        let next = at + end.len();
        if text[next..].starts_with(' ') {
            found.push(text[start..next].trim());
            start = next;
        }
    }
    found.push(text[start..].trim());
    found
}

/// Paragraphs, each with the heading above it. Code is left out.
fn blocks(readme: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = String::new();
    let mut is_code = false;
    let mut only_heading = false;
    for line in without_comments(readme).lines().take(400) {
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
                let is_after_heading = current.starts_with('#') && !current.contains('\n');
                let ends_open = current.ends_with(|c: char| c.is_alphanumeric());
                // So that a quote does not run a heading into its text.
                current.push_str(if is_after_heading && ends_open {
                    ":\n"
                } else {
                    "\n"
                });
            }
            current.push_str(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

/// The first real sentence near the top, for projects without a description.
pub fn opening(readme: &str) -> Option<String> {
    blocks(readme).iter().take(6).find_map(|block| {
        // Without the heading, and without lists, tables, underlines and pictures.
        let is_text = |line: &&str| {
            !line.starts_with(['#', '|', '-', '=', '*', '+', '!', '['])
                && line.split_whitespace().any(|word| !is_mark(word))
        };
        let lines: Vec<&str> = block.lines().map(str::trim).filter(is_text).collect();
        let text = tidy(&lines.join("\n"));
        let first = sentences(&text).into_iter().next()?;
        let words = first.split(' ').filter(|w| w.contains(char::is_alphabetic));
        // Chinese and Japanese do not put spaces between words.
        let is_long = words.count() >= 5 || first.chars().filter(|c| *c > '\u{2e7f}').count() >= 10;
        is_long.then(|| shorten(first, 160))
    })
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
    shorten(&tidy(block), 160)
}

/// One line, without marks, links or pictures.
fn tidy(block: &str) -> String {
    let text: String = block
        .lines()
        .map(|line| line.trim_start_matches(['#', '>', ' ', '*', '-']))
        .collect::<Vec<_>>()
        .join(" ");
    let text = text
        .replace(['*', '`'], "")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "\u{2014}")
        .replace("&amp;", "&");
    let text = without_links(&without_tags(&text));
    let words = text
        .split_whitespace()
        .map(|word| word.trim_matches(['_', '~']));
    let words: Vec<&str> = words
        .filter(|word| !word.is_empty() && !is_mark(word))
        .collect();
    words.join(" ")
}

/// `:warning:`, `[!NOTE]`, or a line drawn with letters.
fn is_mark(word: &str) -> bool {
    let is_rule = word.len() >= 3 && word.chars().all(|c| "=-|#".contains(c));
    if is_rule || word == "|" {
        return true;
    }
    let inside = |start: &str, end: &str| word.strip_prefix(start)?.strip_suffix(end);
    let name = inside(":", ":").or_else(|| inside("[!", "]"));
    let is_ok = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    name.is_some_and(|name| !name.is_empty() && name.chars().all(is_ok))
}

/// Nobody sees `<!-- this -->` on GitHub.
fn without_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("<!--") {
        let Some((_, after)) = comment.split_once("-->") else {
            break;
        };
        out.push_str(before);
        rest = after;
    }
    out + rest
}

/// HTML tags become a space; `a < b` stays.
fn without_tags(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let (before, tag) = rest.split_at(at);
        out.push_str(before);
        let is_tag = tag[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
        match tag.find('>').filter(|_| is_tag) {
            Some(end) => {
                out.push(' ');
                rest = &tag[end + 1..];
            }
            None => {
                out.push('<');
                rest = &tag[1..];
            }
        }
    }
    out + rest
}

/// `[text](address)` becomes `text`, and `![picture](address)` nothing.
fn without_links(text: &str) -> String {
    // Pictures first: badges are pictures inside a link.
    let text = replace_brackets(text, "![", |_| String::new());
    replace_brackets(&text, "[", str::to_string)
}

fn replace_brackets(text: &str, start: &str, with: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(start) {
        let (before, link) = rest.split_at(at);
        out.push_str(before);
        let inside = &link[start.len()..];
        // The next bracket has to be the one that closes this one.
        let end = inside.find(['[', ']']).and_then(|middle| {
            let after = &inside[middle..];
            let (address, close) = match after.strip_prefix("](") {
                Some(address) => (address, ')'),
                // The address stands elsewhere: [text][name].
                None => (after.strip_prefix("][")?, ']'),
            };
            Some((middle, middle + 2 + address.find(close)? + 1))
        });
        if let Some((middle, end)) = end {
            out += &with(&inside[..middle]);
            rest = &inside[end..];
        } else {
            out.push_str(start);
            rest = inside;
        }
    }
    out + rest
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
    fn a_readme_introduces_itself() {
        let gazelle = "# Gazelle\nGazelle is a web framework geared towards private BitTorrent \
                       trackers. Although naturally focusing on music, it can do more.\n\n## Needs\n* Nginx";
        assert_eq!(
            opening(gazelle).unwrap(),
            "Gazelle is a web framework geared towards private BitTorrent trackers."
        );
        let late = "[![build](x)](y)\n\nTool\n====\n\n- one thing that it does well\n\nA small [tracker](z) written in *plain* PHP";
        assert_eq!(
            opening(late).unwrap(),
            "A small tracker written in plain PHP"
        );
        assert!(opening("# \u{66f4}\u{597d}\n\u{8fd9}\u{662f}\u{4e00}\u{4e2a}\u{4e2a}\u{4eba}\u{6d4b}\u{8bd5}\u{9879}\u{76ee}\u{5427}").is_some());
        for nothing in [
            "",
            "# Name",
            "Install me",
            "```\na b c d e f g\n```",
            "| a | b | c | d | e | f |",
        ] {
            assert_eq!(opening(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn goodbye_without_a_successor() {
        let librespot = "# librespot\n*librespot* is a library.\n\n# Unmaintained\n\
            Unfortunately I am unable to maintain librespot anymore. Feel free to fork it.\n";
        assert_eq!(read(librespot), Some((vec![], false)));
        let quote = find(librespot, &own()).unwrap().quote;
        assert!(
            quote.starts_with("Unmaintained: Unfortunately I am"),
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

    /// From real titles and READMEs of December 2026.
    #[test]
    fn owners_who_ask() {
        for text in [
            "URGENT: LOOKING FOR MAINTAINERS",
            "Looking for co-maintainers",
            "Looking for a new developer or maintainer",
            "Looking for 2 maintainers",
            "\u{26a0}\u{fe0f} Maintainer Wanted",
            "**Maintainers are wanted!**",
            "This project needs a new maintainer",
            "pipreqs is up for adoption.",
            "Seeking New Maintainer for hyprland-autoname-workspaces",
            "Looking for a maintainer, please read",
            "Project needs a new maintainer",
        ] {
            assert!(asks(text), "{text}");
        }
        for text in [
            "Adoption agency: registry fix-up for disconnected targets",
            "We are not looking for new maintainers",
            "The maintainers want tests",
            "Looking for a fast way to write to the people who are the maintainer",
            "You need a maintainer to approve this",
            "New maintainer found, thanks",
            "Script to find the fattest cat up for adoption in San Francisco",
            "Maintainer decisions needed: 4 items from PR queue triage",
            "Task: decide how src/history reaches layer 1 (needs a maintainer call)",
            "Forge review of #11655 needs a maintainer",
            "Looking for maintainer feedback on the new API",
            "We need a new release from maintainers",
        ] {
            assert!(!asks(text), "{text}");
        }
        let readme = "# x\n\n[![CI](https://ci/x.svg)](https://ci)\n\nA tool. We are \
            [looking for maintainers](https://github.com/a/x/issues/1) to help! Write to us.";
        assert_eq!(
            find_ask(readme).as_deref(),
            Some("We are looking for maintainers to help!")
        );
        let readme = "# x\n\n## :wave: Maintainers wanted\n\nHey there, see https://a.b/c. Bye.";
        assert_eq!(find_ask(readme).as_deref(), Some("Maintainers wanted"));
        let readme =
            "x\n===\n\n_NOTE: v1.2 is looking for a maintainer, see https://a.b/c_ now. Bye.";
        assert_eq!(
            find_ask(readme).as_deref(),
            Some("NOTE: v1.2 is looking for a maintainer, see https://a.b/c now.")
        );
        assert_eq!(
            find_ask("A fork of x, which is looking for a maintainer"),
            None
        );
        assert_eq!(find_ask("```\nlooking for a maintainer\n```"), None);
    }

    /// From READMEs that the weekly list quoted badly.
    #[test]
    fn a_quote_shows_the_request() {
        let badge = "[![Maintainers Wanted](https://img.shields.io/x.svg)](https://a.b)";
        for (readme, quote) in [
            (
                format!("# x\n\n{badge}\n\nA tool.\n\n## Looking for maintainers\n\nHi."),
                "Looking for maintainers",
            ),
            (format!("# x\n{badge}\n\nA tool."), "Maintainers Wanted"),
            (
                "There is older zellij integration code in the repo, but it is not stable enough to \
                 document as supported; we are looking for maintainers who want to help."
                    .into(),
                "...but it is not stable enough to document as supported; we are looking for \
                 maintainers who want to help.",
            ),
            (
                "These sources are supported on an as-is basis as I'm currently not running any of \
                 them (they are basically looking for a maintainer, please get in touch)."
                    .into(),
                "...they are basically looking for a maintainer, please get in touch).",
            ),
            (
                "We are starting to change directions with our approach to security automation at \
                 this company and are looking for a maintainer"
                    .into(),
                "...directions with our approach to security automation at this company \
                 and are looking for a maintainer",
            ),
        ] {
            assert_eq!(find_ask(&readme).as_deref(), Some(quote));
        }
        let hidden = "# x\n\n<!-- We are looking\nfor a maintainer -->\n\nA tool.";
        assert_eq!(find_ask(hidden), None);
        assert_eq!(without_comments("a <!-- b"), "a <!-- b");
    }

    #[test]
    fn quotes_are_plain_text() {
        for (text, plain) in [
            (
                ":warning: Maintainers Wanted<br/>now",
                "Maintainers Wanted now",
            ),
            ("> [!WARNING]\n> SVGEdit is looking", "SVGEdit is looking"),
            ("### _:warning: Help_ us ###", "Help us"),
            ("a < b and 10:30: ok", "a < b and 10:30: ok"),
            ("<a href=\"x\">Help</a> us", "Help us"),
        ] {
            assert_eq!(tidy(text), plain);
        }
    }

    #[test]
    fn links_become_their_text() {
        assert_eq!(without_links("a [b](c) ![d](e) [f] g"), "a b  [f] g");
        assert_eq!(without_links("[x] see [b](c)"), "[x] see b");
        assert_eq!(without_links("the [b][c] ticket"), "the b ticket");
        assert_eq!(without_links("![d][e] a[1][2"), " a[1][2");
        assert_eq!(
            without_links("x [![CI](https://a/b.svg)](https://c) y"),
            "x  y"
        );
        assert_eq!(without_links("[![CI]()](c) [d [e](f)"), " [d e");
        assert_eq!(without_links("[unfinished](x"), "[unfinished](x");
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
