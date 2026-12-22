//! What the user sees.

use crate::licence;
use crate::name::Name;
use crate::notice::shorten;
use crate::verdict::{Decision, Evidence, Relative, Tally, Tie, Verdict};
use anstyle::{AnsiColor, Style};
use serde_json::{Value, json};
use std::fmt::Write;

const WIDTH: usize = 88;
const MAX_RELATIVES: usize = 6;
const MAX_QUESTIONS: usize = 5;

pub struct Item {
    pub evidence: Evidence,
    pub decision: Decision,
    /// The topic `find` found it under.
    pub topic: Option<&'static str>,
}

impl Item {
    fn name(&self) -> String {
        let name = self.evidence.project.name.as_ref();
        name.map(Name::to_string).unwrap_or_default()
    }

    fn url(&self) -> String {
        url(&self.name())
    }

    fn last_commit(&self) -> String {
        let project = &self.evidence.project;
        match (project.last_by_person(), project.commits.last()) {
            (Some(commit), _) => commit.day.clone(),
            (None, Some(oldest)) => format!("before {}", oldest.day),
            (None, None) => "unknown".into(),
        }
    }

    fn facts(&self) -> String {
        let project = &self.evidence.project;
        let mut facts = vec![
            count(project.stars, "star"),
            count(project.open_issues, "open issue"),
        ];
        facts.extend(project.language.clone());
        facts.push(match project.size_kb {
            kb @ 0..1024 => format!("{kb} KB"),
            kb => format!("{} MB", kb / 1024),
        });
        facts.join(", ")
    }

    fn licence(&self) -> &str {
        match self.evidence.project.licence.as_deref() {
            None => "no licence found",
            Some("NOASSERTION") => "licence not recognised",
            Some(licence) => licence,
        }
    }

    /// What people did in the last year, answered or not.
    fn demand(&self) -> String {
        let demand = &self.evidence.project.demand;
        let parts: Vec<String> = [
            (demand.issues, "new issue"),
            (demand.pulls, "pull request"),
            (demand.forks, "fork"),
        ]
        .into_iter()
        .filter(|(tally, _)| tally.count > 0)
        .map(|(Tally { count: n, is_more }, what)| {
            if is_more {
                format!("at least {}", count(n, what))
            } else {
                count(n, what)
            }
        })
        .collect();
        if parts.is_empty() {
            "no new issues, pull requests or forks".into()
        } else {
            parts.join(", ")
        }
    }

    fn setup(&self) -> String {
        let setup = &self.evidence.project.setup;
        let parts: Vec<&str> = [
            (setup.tests, "a tests folder"),
            (setup.ci, "automatic checks"),
            (setup.container, "a Docker file"),
        ]
        .into_iter()
        .filter_map(|(has, what)| has.then_some(what))
        .collect();
        parts.join(", ")
    }

    /// Without what could not be read, a zero would be a claim.
    fn is_read(&self) -> bool {
        self.evidence.project.last_by_person().is_some() || self.evidence.problem.is_none()
    }

    fn brief(&self, out: &mut String, number: usize) {
        let project = &self.evidence.project;
        let verdict = self.decision.verdict;
        let (bold, dim) = (Style::new().bold(), Style::new().dimmed());
        let topic = self.topic.map(|t| format!("  {dim}{t}{dim:#}"));
        let _ = writeln!(
            out,
            " {number:>3}. {bold}{}{bold:#}{}",
            self.name(),
            topic.unwrap_or_default()
        );
        let _ = writeln!(out, "      {}", url(&self.name()));
        if !project.description.is_empty() {
            wrap(out, 6, &shorten(&project.description, 160));
        }
        if !matches!(verdict, Verdict::WorthALook | Verdict::StillActive) {
            wrap(out, 6, &self.decision.reason);
        }
        if self.is_read() {
            let facts = format!("{}, {}", self.facts(), self.licence());
            wrap(out, 6, &facts);
            let last = format!(
                "Last commit {}. Last year: {}",
                self.last_commit(),
                self.demand()
            );
            wrap(out, 6, &last);
        }
        if let Some(page) = &project.homepage {
            wrap(out, 6, &format!("Website {page}"));
        }
        // A living project's forks are not news.
        if verdict == Verdict::StillActive {
            return;
        }
        if let Some(next) = self.decision.successors.first() {
            let _ = writeln!(out, "      Now at {}", url(&next.name));
            return;
        }
        let leads = &self.decision.leads;
        let notable: Vec<&Relative> = leads.iter().filter(|r| is_notable(r)).take(2).collect();
        for r in &notable {
            let _ = writeln!(out, "      Also active: {}", url(&r.name));
        }
        let rest = leads.len() - notable.len();
        if rest > 0 {
            let other = if notable.is_empty() { "" } else { "other " };
            let _ = writeln!(out, "      {} with recent commits", {
                let noun = if rest == 1 { "copy" } else { "copies" };
                format!("{rest} {other}small {noun}")
            });
        }
    }

    /// Everything about one project.
    pub fn text(&self) -> String {
        let project = &self.evidence.project;
        let mut out = format!("{}  {}\n", label(self.decision.verdict), self.name());
        wrap(&mut out, 4, &self.decision.reason);
        out.push('\n');
        row(&mut out, "repo", &self.url());
        if !project.description.is_empty() {
            row(&mut out, "about", &project.description);
        }
        if let Some(page) = &project.homepage {
            row(&mut out, "website", page);
        }
        if !project.topics.is_empty() {
            let topics: Vec<&str> = project.topics.iter().take(10).map(String::as_str).collect();
            row(&mut out, "topics", &topics.join(", "));
        }
        row(&mut out, "facts", &self.facts());
        let licence = match licence::meaning(self.licence()) {
            Some(meaning) => format!("{}: {meaning}", self.licence()),
            None => self.licence().to_string(),
        };
        row(&mut out, "licence", &licence);
        if self.is_read() {
            row(&mut out, "last year", &self.demand());
        }
        if !self.setup().is_empty() {
            row(&mut out, "has", &self.setup());
        }
        let title = project.last_by_person().map_or("", |c| c.title.as_str());
        let commit = format!("{}  {title}", self.last_commit());
        row(&mut out, "commit", &shorten(&commit, 72));
        if let Some((day, tag)) = &project.release {
            row(&mut out, "release", &format!("{day}  {tag}"));
        }
        if project.is_archived {
            row(&mut out, "archived", "yes, so you would have to fork it");
        }
        if let Some(notice) = &project.notice {
            row(&mut out, "README", &format!("\"{}\"", notice.quote));
            for name in &notice.moved_to {
                row(&mut out, "points to", &url(name));
            }
        }
        relatives(&mut out, "Carried on by", &self.decision.successors);
        relatives(&mut out, "Also active", &self.decision.leads);
        if !self.evidence.questions.is_empty() {
            out.push_str("\n    Asked in its issues\n");
            for question in self.evidence.questions.iter().take(MAX_QUESTIONS) {
                let title = shorten(&question.title, 60);
                wrap(&mut out, 6, &format!("{}  {title}", question.day));
                let _ = writeln!(out, "        {}/issues/{}", self.url(), question.number);
            }
        }
        out
    }

    pub fn json(&self) -> Value {
        let project = &self.evidence.project;
        let relative = |r: &Relative| {
            let ahead = match r.tie {
                Tie::Fork { ahead } => ahead,
                _ => None,
            };
            json!({
                "name": r.name.to_string(),
                "url": url(&r.name),
                "stars": r.stars,
                "last_commit": r.day,
                "tie": tie_id(r.tie),
                "commits_ahead": ahead,
            })
        };
        let relatives = |list: &[Relative]| list.iter().map(relative).collect::<Vec<_>>();
        let last = project
            .last_by_person()
            .map(|c| json!({ "day": c.day, "title": c.title, "sha": c.sha }));
        let release = project
            .release
            .as_ref()
            .map(|(day, tag)| json!({ "day": day, "tag": tag }));
        let points_to: Vec<String> = project
            .notice
            .iter()
            .flat_map(|n| n.moved_to.iter().map(Name::to_string))
            .collect();
        let tally = |t: Tally| json!({ "count": t.count, "or_more": t.is_more });
        let demand = &project.demand;
        let issues: Vec<Value> = self
            .evidence
            .questions
            .iter()
            .map(|q| {
                let url = format!("{}/issues/{}", self.url(), q.number);
                json!({ "number": q.number, "url": url, "day": q.day, "title": q.title })
            })
            .collect();
        json!({
            "name": self.name(),
            "url": self.url(),
            "verdict": plain_label(self.decision.verdict).to_lowercase().replace(' ', "_"),
            "reason": self.decision.reason,
            "description": project.description,
            "found_under": self.topic,
            "website": project.homepage,
            "topics": project.topics,
            "last_year": {
                "issues": tally(demand.issues),
                "pull_requests": tally(demand.pulls),
                "forks": tally(demand.forks),
            },
            "has": {
                "tests": project.setup.tests,
                "automatic_checks": project.setup.ci,
                "docker": project.setup.container,
            },
            "stars": project.stars,
            "open_issues": project.open_issues,
            "language": project.language,
            "size_kb": project.size_kb,
            "licence": project.licence,
            "licence_meaning": project.licence.as_deref().and_then(licence::meaning),
            "archived": project.is_archived,
            "last_commit_by_person": last,
            "release": release,
            "readme_notice": project.notice.as_ref().map(|n| &n.quote),
            "readme_points_to": points_to,
            "successors": relatives(&self.decision.successors),
            "leads": relatives(&self.decision.leads),
            "issues": issues,
        })
    }

    pub fn markdown(&self) -> String {
        let project = &self.evidence.project;
        let name = self.name();
        let mut out = format!(
            "## [{name}](https://github.com/{name})\n\n**{}.** {}\n\n",
            plain_label(self.decision.verdict),
            escape(&self.decision.reason)
        );
        if !project.description.is_empty() {
            let _ = writeln!(out, "{}\n", escape(&project.description));
        }
        let _ = writeln!(out, "- {}", escape(&self.facts()));
        let _ = writeln!(out, "- Licence: {}", escape(self.licence()));
        let _ = writeln!(out, "- Last commit by a person: {}", self.last_commit());
        if self.is_read() {
            let _ = writeln!(out, "- In the last year: {}", self.demand());
        }
        if !self.setup().is_empty() {
            let _ = writeln!(out, "- Has {}", self.setup());
        }
        if let Some(page) = &project.homepage {
            let _ = writeln!(out, "- Website: {}", escape(page));
        }
        if let Some((day, tag)) = &project.release {
            let _ = writeln!(out, "- Last release: {day}, {}", escape(tag));
        }
        if let Some(notice) = &project.notice {
            let _ = writeln!(out, "- README: \"{}\"", escape(&notice.quote));
            for name in &notice.moved_to {
                let _ = writeln!(
                    out,
                    "- README points to [{name}](https://github.com/{name})"
                );
            }
        }
        for (title, list) in [
            ("Carried on by", &self.decision.successors),
            ("Also active:", &self.decision.leads),
        ] {
            for r in list.iter().take(MAX_RELATIVES) {
                let link = format!("[{0}](https://github.com/{0})", r.name);
                let _ = writeln!(out, "- {title} {link} ({})", describe(r));
            }
        }
        for q in self.evidence.questions.iter().take(MAX_QUESTIONS) {
            let title = escape(&q.title);
            let link = format!("https://github.com/{name}/issues/{}", q.number);
            let _ = writeln!(
                out,
                "- [Issue {}]({link}) from {}: {title}",
                q.number, q.day
            );
        }
        out
    }
}

/// A few lines for each project, numbered.
pub fn list(items: &[Item]) -> String {
    let mut out = String::new();
    let mut last = None;
    for (i, item) in items.iter().enumerate() {
        let verdict = item.decision.verdict;
        if last != Some(verdict) {
            let gap = if last.is_some() { "\n" } else { "" };
            let _ = writeln!(out, "{gap}{}", label(verdict));
            last = Some(verdict);
        }
        item.brief(&mut out, i + 1);
    }
    if items.is_empty() {
        out.push_str("Nothing matches. Try fewer stars or fewer quiet years.\n");
    }
    out
}

/// A report on all of them.
pub fn markdown(items: &[Item]) -> String {
    let list: Vec<String> = items.iter().map(Item::markdown).collect();
    list.join("\n")
}

fn label(verdict: Verdict) -> String {
    let color = match verdict {
        Verdict::WorthALook => AnsiColor::Green,
        Verdict::MovedOn | Verdict::StillActive => AnsiColor::Cyan,
        Verdict::NoClearLicence | Verdict::Unclear => AnsiColor::Yellow,
    };
    let style = Style::new().bold().fg_color(Some(color.into()));
    format!("{style}{}{style:#}", plain_label(verdict).to_uppercase())
}

fn plain_label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::WorthALook => "Worth a look",
        Verdict::NoClearLicence => "No clear licence",
        Verdict::MovedOn => "Moved on",
        Verdict::StillActive => "Still active",
        Verdict::Unclear => "Unclear",
    }
}

fn tie_id(tie: Tie) -> &'static str {
    match tie {
        Tie::ReadmePoints => "readme_points_to_it",
        Tie::Original => "original",
        Tie::SameHistory => "same_history",
        Tie::Fork { .. } => "fork",
        Tie::NamesIt => "names_this_project",
    }
}

/// Worth a line in a list; `check` shows them all.
fn is_notable(r: &Relative) -> bool {
    let has_work = matches!(r.tie, Tie::Fork { ahead: Some(ahead) } if ahead >= 10);
    r.stars >= 5 || has_work
}

fn describe(r: &Relative) -> String {
    let how = match r.tie {
        Tie::ReadmePoints => "named in the README".into(),
        Tie::Original => "the original".into(),
        Tie::SameHistory => "contains its commits".into(),
        Tie::Fork { ahead: Some(n) } => format!("fork, {} ahead", count(n, "commit")),
        Tie::Fork { ahead: None } => "fork, could not be compared".into(),
        Tie::NamesIt => "mentions it in its README".into(),
    };
    let day = r.day.as_deref().unwrap_or("unknown");
    format!("{how}, {}, last commit {day}", count(r.stars, "star"))
}

fn relatives(out: &mut String, title: &str, list: &[Relative]) {
    if list.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n    {title}");
    for relative in list.iter().take(MAX_RELATIVES) {
        let _ = writeln!(out, "      {}", url(&relative.name));
        let _ = writeln!(out, "        {}", describe(relative));
    }
    if list.len() > MAX_RELATIVES {
        let _ = writeln!(out, "      and {} more", list.len() - MAX_RELATIVES);
    }
}

/// The project's page on GitHub. Most terminals let you open it with a click.
fn url(name: &impl std::fmt::Display) -> String {
    format!("https://github.com/{name}")
}

fn count(number: u64, what: &str) -> String {
    format!("{number} {what}{}", if number == 1 { "" } else { "s" })
}

fn row(out: &mut String, label: &str, value: &str) {
    let mut text = String::new();
    wrap(&mut text, 14, value);
    let _ = writeln!(out, "    {label:<9} {}", text.trim());
}

fn wrap(out: &mut String, indent: usize, text: &str) {
    let text = clean(text);
    let mut line = String::new();
    for word in text.trim().split(' ') {
        let is_full = indent + line.chars().count() + 1 + word.chars().count() > WIDTH;
        if !line.is_empty() && is_full {
            let _ = writeln!(out, "{:indent$}{}", "", line.trim_end());
            line.clear();
        } else if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    let _ = writeln!(out, "{:indent$}{}", "", line.trim_end());
}

/// Text from GitHub must not move the cursor, change colours or reverse the
/// text around it.
pub fn clean(text: &str) -> String {
    let is_hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{061c}' | '\u{feff}')
    };
    text.chars()
        .map(|c| if is_hidden(c) { ' ' } else { c })
        .collect()
}

/// For Markdown: no links, HTML or tables from outside, and no `@name`, which
/// would notify that person when the report is pasted on GitHub.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in clean(text).chars() {
        match c {
            '@' => out.push_str("@<!-- -->"),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#' | '~' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_text_stays_text() {
        assert_eq!(clean("a\x1b[31m\nb\u{202e}c"), "a [31m b c");
        assert_eq!(
            escape("@me <b> [x](y) #1"),
            "@<!-- -->me \\<b\\> \\[x\\](y) \\#1"
        );
    }

    #[test]
    fn every_project_has_its_link() {
        use crate::verdict::{Commit, Project, decide};
        let name = |n| Name::parse(n).unwrap();
        let evidence = Evidence {
            project: Project {
                name: Some(name("old/tool")),
                licence: Some("MIT".into()),
                commits: vec![Commit {
                    sha: "a".into(),
                    day: "2020-01-01".into(),
                    title: "t".into(),
                    is_bot: false,
                }],
                ..Project::default()
            },
            relatives: vec![Relative {
                name: name("new/tool"),
                stars: 50,
                is_archived: false,
                day: Some("2026-11-01".into()),
                tie: Tie::SameHistory,
            }],
            ..Evidence::default()
        };
        let decision = decide(&evidence, "2025-12-08");
        assert_eq!(decision.verdict, Verdict::MovedOn);
        let item = Item {
            evidence,
            decision,
            topic: Some("crm"),
        };
        let list = list(std::slice::from_ref(&item));
        assert!(list.contains("https://github.com/old/tool"), "{list}");
        assert!(
            list.contains("Now at https://github.com/new/tool"),
            "{list}"
        );
        assert!(
            item.text()
                .contains("repo      https://github.com/old/tool")
        );
        let json = item.json();
        assert_eq!(json["url"], "https://github.com/old/tool");
        assert_eq!(json["successors"][0]["url"], "https://github.com/new/tool");
    }

    #[test]
    fn wraps() {
        let mut out = String::new();
        wrap(&mut out, 6, &"word ".repeat(60));
        let is_ok = |line: &str| line.len() <= WIDTH && line.starts_with("      w");
        assert!(out.lines().all(is_ok), "{out}");
        assert_eq!(out.matches("word").count(), 60);
    }
}
