//! How it looks in a terminal: lines of styled words, used by the plain
//! output and the full-screen view alike.

use crate::date::span;
use crate::licence;
use crate::notice::shorten;
use crate::registry::{Downloads, Period, Usage};
use crate::report::{self, Item, clean, count, is_notable, page};
use crate::verdict::{Relative, Tie, Verdict};
use anstyle::{AnsiColor, Style};
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Plain,
    Strong,
    Quiet,
    Good,
    Warn,
    Bad,
    Accent,
    Link,
}

pub type Line = Vec<(Role, String)>;

static IS_RICH: AtomicBool = AtomicBool::new(false);

/// Stars and arrows, for terminals that surely have them. Otherwise ASCII.
pub fn use_rich_signs(is_rich: bool) {
    IS_RICH.store(is_rich, Ordering::Relaxed);
}

struct Signs {
    star: &'static str,
    dot: &'static str,
    arrow: &'static str,
    block: &'static str,
    rule: &'static str,
}

fn signs() -> &'static Signs {
    if is_rich() {
        &Signs {
            star: "★",
            dot: " · ",
            arrow: "→",
            block: "▌",
            rule: "─",
        }
    } else {
        &Signs {
            star: "*",
            dot: " - ",
            arrow: "->",
            block: "|",
            rule: "-",
        }
    }
}

pub fn role_of(verdict: Verdict) -> Role {
    match verdict {
        Verdict::OwnerAsks | Verdict::WorthALook => Role::Good,
        Verdict::MovedOn | Verdict::StillActive => Role::Accent,
        Verdict::NoClearLicence | Verdict::Unclear => Role::Warn,
    }
}

pub fn is_rich() -> bool {
    IS_RICH.load(Ordering::Relaxed)
}

/// A bar in the colour of the answer, before a project.
pub fn bar() -> &'static str {
    signs().block
}

pub fn style(role: Role) -> Style {
    let color = |c: AnsiColor| Style::new().fg_color(Some(c.into()));
    match role {
        Role::Plain => Style::new(),
        Role::Strong => Style::new().bold(),
        // Bright black is invisible in some themes.
        Role::Quiet => Style::new().dimmed(),
        Role::Good => color(AnsiColor::BrightGreen),
        Role::Warn => color(AnsiColor::BrightYellow),
        Role::Bad => color(AnsiColor::BrightRed),
        Role::Accent => color(AnsiColor::BrightCyan),
        Role::Link => color(AnsiColor::BrightBlue),
    }
}

pub fn paint(lines: &[Line]) -> String {
    let mut out = String::new();
    for line in lines {
        for (role, text) in line {
            let style = style(*role);
            let _ = write!(out, "{style}{text}{style:#}");
        }
        out.push('\n');
    }
    out
}

/// 2466 as "2,466", 58392992 as "58.4M".
pub fn short_number(n: u64) -> String {
    let tenths = |unit: u64, name: &str| {
        let tenths = (n + unit / 20) / (unit / 10);
        if tenths >= 1000 {
            format!("{}{name}", tenths / 10)
        } else {
            format!("{}.{}{name}", tenths / 10, tenths % 10)
        }
    };
    match n {
        999_950_000.. => tenths(1_000_000_000, "B"),
        1_000_000.. => tenths(1_000_000, "M"),
        100_000.. => format!("{}k", n / 1000),
        1000.. => format!("{},{:03}", n / 1000, n % 1000),
        _ => n.to_string(),
    }
}

pub fn downloads(downloads: Downloads) -> String {
    let period = match downloads.period {
        Period::Month => "a month",
        Period::NinetyDays => "in 90 days",
        Period::Ever => "in all",
    };
    format!("{} downloads {period}", short_number(downloads.count))
}

/// Words wrapped to a width; words of one role stay together where they fit.
struct Writer {
    lines: Vec<Line>,
    width: usize,
}

impl Writer {
    fn new(width: usize) -> Self {
        Self {
            lines: Vec::new(),
            width: width.max(30),
        }
    }

    fn blank(&mut self) {
        if self.lines.last().is_some_and(|line| !line.is_empty()) {
            self.lines.push(Vec::new());
        }
    }

    /// Text from outside goes through here, so it is always cleaned.
    fn wrap(&mut self, indent: usize, parts: &[(Role, &str)]) {
        self.wrap_after(indent, vec![(Role::Plain, " ".repeat(indent))], parts);
    }

    fn wrap_after(&mut self, indent: usize, start: Line, parts: &[(Role, &str)]) {
        let mut line = start;
        let mut used: usize = line.iter().map(|(_, text)| text.width()).sum();
        let mut is_start = true;
        let mut ended_open = false;
        for (role, text) in parts {
            let text = clean(text);
            // A part that begins without a space continues the word before it.
            let mut glue = !text.starts_with(' ') && !ended_open;
            ended_open = text.ends_with(' ');
            for word in text.split(' ').filter(|word| !word.is_empty()) {
                let gap = usize::from(!is_start && !glue);
                if !is_start && used + gap + word.width() > self.width {
                    self.lines.push(std::mem::take(&mut line));
                    line.push((Role::Plain, " ".repeat(indent)));
                    used = indent;
                } else if gap == 1 {
                    line.push((*role, " ".into()));
                    used += 1;
                }
                used += word.width();
                line.push((*role, word.into()));
                is_start = false;
                glue = false;
            }
        }
        self.lines.push(line);
    }

    fn link(&mut self, indent: usize, before: &str, url: &str) {
        self.lines.push(vec![
            (Role::Quiet, format!("{:indent$}{before}", "")),
            (Role::Link, clean(url)),
        ]);
    }

    fn heading(&mut self, text: &str) {
        self.blank();
        let rule = signs()
            .rule
            .repeat(self.width.saturating_sub(text.width() + 5).min(40));
        self.lines.push(vec![
            (Role::Strong, format!("  {text} ")),
            (Role::Quiet, rule),
        ]);
    }

    fn row(&mut self, label: &str, parts: &[(Role, &str)]) {
        let start = vec![(Role::Quiet, format!("    {label:<12}"))];
        self.wrap_after(16, start, parts);
    }
}

/// Cuts at a display width.
pub fn cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.into();
    }
    let mut used = 0;
    let fits = |c: &char| {
        used += c.width().unwrap_or(0);
        used + 2 <= width
    };
    let mut cut: String = text.chars().take_while(fits).collect();
    cut.push_str("..");
    cut
}

/// How long it has been quiet, with a colour for how long.
fn age(item: &Item, is_short: bool) -> (Role, String) {
    match item.last_day() {
        Some(day) => {
            let years = span(day, &item.today, true);
            let role = match years.strip_suffix('y').and_then(|y| y.parse::<u32>().ok()) {
                None => Role::Good,
                Some(1..=2) => Role::Warn,
                Some(_) => Role::Bad,
            };
            (role, span(day, &item.today, is_short))
        }
        None => (Role::Quiet, "unknown".into()),
    }
}

/// For one line of a list.
pub fn short_age(item: &Item) -> (Role, String) {
    age(item, true)
}

fn usage_text(usage: &Usage) -> Option<String> {
    let package = &usage.package;
    let downloads = downloads(usage.downloads?);
    Some(format!(
        "{downloads}, {} {}",
        package.registry.name(),
        package.name
    ))
}

/// A few lines for one project in a list.
fn card(out: &mut Writer, item: &Item, number: usize) {
    let sign = signs();
    let project = &item.evidence.project;
    let verdict = item.decision.verdict;
    let name = item.name();
    let stars = format!("{} {}", sign.star, short_number(project.stars));
    let left = 6 + name.width();
    let gap = out.width.saturating_sub(left + stars.width()).max(2);
    out.lines.push(vec![
        (Role::Quiet, format!(" {number:>3}  ")),
        (Role::Strong, name),
        (Role::Plain, " ".repeat(gap)),
        (Role::Warn, stars),
    ]);
    let about = project.about();
    if !about.is_empty() {
        out.wrap(6, &[(Role::Plain, &shorten(&about, 170))]);
    }
    if let Some(ask) = &project.ask {
        let place = match &ask.issue {
            Some((day, number)) => format!("  issue #{number}, {day}"),
            None => "  in its README".into(),
        };
        let quote = format!("\"{}\"", shorten(&ask.quote, 110));
        out.wrap(6, &[(Role::Good, &quote), (Role::Quiet, &place)]);
    } else if !matches!(verdict, Verdict::WorthALook | Verdict::StillActive) {
        out.wrap(6, &[(Role::Quiet, &item.decision.reason)]);
    }
    if item.is_read() {
        let (role, age) = age(item, false);
        let mut facts = vec![item.language(), item.licence().to_string(), item.size()];
        facts.extend(item.tag.clone());
        let facts = format!("{}{}", sign.dot, facts.join(sign.dot));
        let (before, after) = if role == Role::Good {
            ("last commit ", " ago")
        } else {
            ("quiet for ", "")
        };
        out.wrap(
            6,
            &[
                (Role::Quiet, before),
                (role, &age),
                (Role::Quiet, after),
                (Role::Quiet, &facts),
            ],
        );
        let demand = format!("last year: {}", item.demand());
        out.wrap(6, &[(Role::Quiet, &demand)]);
    }
    if let Some(usage) = &item.evidence.usage {
        if let Some(text) = usage_text(usage) {
            out.wrap(6, &[(Role::Accent, &text)]);
        }
        if let Some(why) = &usage.deprecated {
            let registry = usage.package.registry.name();
            out.wrap(
                6,
                &[(Role::Bad, &format!("{registry}: {}", shorten(why, 110)))],
            );
        }
    }
    if let Some(wish) = item.evidence.wishes.first() {
        let text = format!(
            "most wanted: {} (+{})",
            shorten(&wish.title, 70),
            wish.votes
        );
        out.wrap(6, &[(Role::Quiet, &text)]);
    }
    out.link(6, "", &item.url());
    // A living project's forks are not news.
    if verdict == Verdict::StillActive {
        return;
    }
    if let Some(next) = item.decision.successors.first() {
        out.link(6, &format!("{} now at ", sign.arrow), &page(&next.name));
        return;
    }
    let leads = &item.decision.leads;
    let notable: Vec<&Relative> = leads.iter().filter(|r| is_notable(r)).take(2).collect();
    for r in &notable {
        out.link(6, "also active: ", &page(&r.name));
    }
    let rest = leads.len() - notable.len();
    if rest > 0 {
        let other = if notable.is_empty() { "" } else { "other " };
        let noun = if rest == 1 { "copy" } else { "copies" };
        out.wrap(
            6,
            &[(
                Role::Quiet,
                &format!("{rest} {other}small {noun} with recent commits"),
            )],
        );
    }
}

/// A numbered list, grouped by answer.
pub fn list(items: &[Item], notes: &[String], width: usize) -> Vec<Line> {
    let mut out = Writer::new(width);
    let mut last = None;
    for (i, item) in items.iter().enumerate() {
        let verdict = item.decision.verdict;
        out.blank();
        if last != Some(verdict) {
            let n = items
                .iter()
                .filter(|other| other.decision.verdict == verdict)
                .count();
            let label = report::label(verdict).to_uppercase();
            out.lines.push(vec![
                (role_of(verdict), format!("{} {label} ", signs().block)),
                (Role::Quiet, n.to_string()),
            ]);
            last = Some(verdict);
        }
        card(&mut out, item, i + 1);
    }
    if items.is_empty() {
        out.wrap(0, &[(Role::Plain, "Nothing matches.")]);
    }
    if !notes.is_empty() {
        out.blank();
    }
    for note in notes {
        out.wrap(0, &[(Role::Quiet, note)]);
    }
    out.lines
}

const MOST: usize = 6;

/// Everything about one project.
pub fn detail(item: &Item, width: usize) -> Vec<Line> {
    let sign = signs();
    let mut out = Writer::new(width);
    let evidence = &item.evidence;
    let project = &evidence.project;
    let verdict = item.decision.verdict;
    let stars = format!("   {} {}", sign.star, short_number(project.stars));
    out.wrap(2, &[(Role::Strong, &item.name()), (Role::Warn, &stars)]);
    let label = format!("{} {}", sign.block, report::label(verdict).to_uppercase());
    out.wrap(2, &[(role_of(verdict), &label)]);
    out.wrap(2, &[(Role::Plain, &item.decision.reason)]);
    let about = project.about();
    if !about.is_empty() {
        out.blank();
        out.wrap(2, &[(Role::Plain, &about)]);
    }
    out.link(2, "", &item.url());
    if let Some(site) = &project.homepage {
        out.link(2, "", site);
    }

    if project.ask.is_some() || evidence.owner_seen.is_some() || project.notice.is_some() {
        out.heading("The owner");
        if let Some(ask) = &project.ask {
            out.row("asks", &[(Role::Good, &format!("\"{}\"", ask.quote))]);
            if let Some((day, number)) = &ask.issue {
                out.row("since", &[(Role::Plain, day)]);
                out.link(16, "", &format!("{}/issues/{number}", item.url()));
            }
        }
        let asked = project.ask.as_ref().map(|ask| ask.quote.as_str());
        if let Some(notice) = &project.notice
            && (!asked.is_some_and(|ask| notice.quote.starts_with(ask))
                || !notice.moved_to.is_empty())
        {
            out.row("README", &[(Role::Plain, &format!("\"{}\"", notice.quote))]);
            for name in &notice.moved_to {
                out.link(16, "points to ", &page(name));
            }
        }
        if let Some((name, day)) = &evidence.owner_seen {
            let ago = span(day, &item.today, false);
            let is_around = ago.contains("month") && !ago.contains("year");
            let role = if is_around { Role::Good } else { Role::Warn };
            out.row(
                "last seen",
                &[
                    (role, &format!("{ago} ago")),
                    (Role::Quiet, &format!(" in {name}, {day}")),
                ],
            );
        }
    }

    out.heading("The code");
    let (role, age) = age(item, false);
    out.row(
        "last commit",
        &[
            (role, &format!("{age} ago")),
            (Role::Quiet, &format!(" {}", item.last_commit())),
        ],
    );
    if let Some(commit) = project.last_by_person() {
        out.row("", &[(Role::Quiet, &shorten(&commit.title, 72))]);
    }
    if let Some(day) = &project.created {
        out.row("began", &[(Role::Plain, day)]);
    }
    if let Some((day, tag)) = &project.release {
        out.row("release", &[(Role::Plain, &format!("{tag}, {day}"))]);
    }
    let facts = [item.language(), item.size()].join(sign.dot);
    out.row("facts", &[(Role::Plain, &facts)]);
    if let Some(aged) = item.aged() {
        out.row("age", &[(Role::Warn, aged)]);
    }
    let licence = match licence::meaning(item.licence()) {
        Some(meaning) => format!("{}: {meaning}", item.licence()),
        None => item.licence().to_string(),
    };
    out.row("licence", &[(Role::Plain, &licence)]);
    if item.is_read() {
        let setup = item.setup();
        let setup = if setup.is_empty() {
            "no tests folder, automatic checks or Docker file found".into()
        } else {
            setup
        };
        out.row("has", &[(Role::Plain, &setup)]);
    }
    if project.people > 0 {
        let people = if project.people == 1 {
            "1 person".into()
        } else {
            format!("{} people", project.people)
        };
        out.row("written by", &[(Role::Plain, &people)]);
    }
    if project.is_archived {
        out.row(
            "archived",
            &[(Role::Warn, "yes, so you would have to fork it")],
        );
    }
    if !project.topics.is_empty() {
        let topics: Vec<&str> = project.topics.iter().take(10).map(String::as_str).collect();
        out.row("topics", &[(Role::Quiet, &topics.join(", "))]);
    }

    out.heading("Who wants it");
    if let Some(usage) = &evidence.usage {
        if let Some(text) = usage_text(usage) {
            out.row("used", &[(Role::Accent, &text)]);
        }
        if let Some(why) = &usage.deprecated {
            out.row(usage.package.registry.name(), &[(Role::Bad, why)]);
        }
        out.link(16, "", &usage.package.registry.page(&usage.package.name));
    }
    if item.is_read() {
        out.row("last year", &[(Role::Plain, &item.demand())]);
        out.row(
            "open",
            &[(Role::Plain, &count(project.open_issues, "issue"))],
        );
    }
    for wish in &evidence.wishes {
        out.row(
            &format!("+{}", wish.votes),
            &[(Role::Plain, &shorten(&wish.title, 90))],
        );
        out.link(16, "", &format!("{}/issues/{}", item.url(), wish.number));
    }

    relatives(&mut out, "Carried on by", &item.decision.successors);
    relatives(&mut out, "Also active", &item.decision.leads);
    if !evidence.questions.is_empty() {
        out.heading("Asked in its issues");
        for question in evidence.questions.iter().take(5) {
            out.wrap(
                4,
                &[
                    (Role::Quiet, &question.day),
                    (Role::Plain, &format!("  {}", shorten(&question.title, 80))),
                ],
            );
            out.link(6, "", &format!("{}/issues/{}", item.url(), question.number));
        }
    }
    out.lines
}

fn relatives(out: &mut Writer, title: &str, list: &[Relative]) {
    if list.is_empty() {
        return;
    }
    out.heading(title);
    for relative in list.iter().take(MOST) {
        let role = if matches!(relative.tie, Tie::NamesIt) {
            Role::Quiet
        } else {
            Role::Plain
        };
        out.link(4, "", &page(&relative.name));
        out.wrap(6, &[(role, &report::describe(relative))]);
    }
    if list.len() > MOST {
        out.wrap(
            4,
            &[(Role::Quiet, &format!("and {} more", list.len() - MOST))],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        for (n, text) in [
            (7, "7"),
            (2466, "2,466"),
            (25_619, "25,619"),
            (570_120, "570k"),
            (1_000_000, "1.0M"),
            (58_392_992, "58.4M"),
            (457_697_977, "457M"),
            (1_234_000_000, "1.2B"),
        ] {
            assert_eq!(short_number(n), text);
        }
    }

    #[test]
    fn wraps_inside_the_width() {
        let mut out = Writer::new(40);
        out.wrap(
            6,
            &[
                (Role::Plain, &"word ".repeat(30)),
                (Role::Quiet, " \u{65e5}\u{672c}\u{8a9e}\x1b[31m"),
            ],
        );
        assert!(out.lines.len() > 3);
        for line in &out.lines {
            let text: String = line.iter().map(|(_, text)| text.as_str()).collect();
            assert!(
                text.width() <= 40 && text.starts_with("      ") && !text.contains('\x1b'),
                "{text:?}"
            );
        }
        // Parts that touch stay together.
        let mut out = Writer::new(40);
        out.wrap(
            0,
            &[
                (Role::Plain, "quiet for "),
                (Role::Bad, "5 years"),
                (Role::Plain, ", Rust"),
            ],
        );
        let text: String = out.lines[0].iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(text, "quiet for 5 years, Rust");
    }

    #[test]
    fn cuts_by_width() {
        assert_eq!(cut("abcdef", 6), "abcdef");
        assert_eq!(cut("abcdefg", 6), "abcd..");
        assert_eq!(
            cut("\u{65e5}\u{672c}\u{8a9e}\u{65e5}", 6),
            "\u{65e5}\u{672c}.."
        );
    }
}
