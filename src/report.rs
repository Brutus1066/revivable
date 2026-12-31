//! One project's answer, and its JSON and Markdown forms.

use crate::licence;
use crate::name::Name;
use crate::notice::shorten;
use crate::registry::Period;
use crate::verdict::{Decision, Evidence, Relative, Tally, Tie, Verdict};
use crate::view::{downloads, short_number};
use serde_json::{Value, json};
use std::fmt::Write;

const MAX_RELATIVES: usize = 6;
const MAX_QUESTIONS: usize = 5;

#[derive(Clone)]
pub struct Item {
    pub evidence: Evidence,
    pub decision: Decision,
    /// Why it is in the list: a GitHub topic, or the package that led here.
    pub tag: Option<String>,
    pub today: String,
    /// What changed since it was put on the shortlist.
    pub news: Option<String>,
    /// How close it is to what was asked for, 0 first.
    pub rank: usize,
}

impl Item {
    pub fn name(&self) -> String {
        let name = self.evidence.project.name.as_ref();
        name.map(Name::to_string).unwrap_or_default()
    }

    pub fn url(&self) -> String {
        page(&self.name())
    }

    /// The last work by a person, as far as it was read.
    pub fn last_day(&self) -> Option<&str> {
        let project = &self.evidence.project;
        let commit = project.last_by_person().or(project.commits.last())?;
        Some(&commit.day)
    }

    /// What the age of the code means for its language, when that is certain enough to say.
    pub fn aged(&self) -> Option<&'static str> {
        let day = self.last_day()?;
        match self.evidence.project.language.as_deref()? {
            "PHP" if day < "2015-12-03" => {
                Some("older than PHP 7 of 2015, which removed the mysql_ functions of that time")
            }
            "PHP" if day < "2020-11-26" => {
                Some("older than PHP 8 of 2020, so expect changes before it runs")
            }
            "Python" if day < "2015-01-01" => {
                Some("from the time of Python 2, which ended in 2020, so it may need changes")
            }
            _ => None,
        }
    }

    pub fn last_commit(&self) -> String {
        let project = &self.evidence.project;
        match (project.last_by_person(), project.commits.last()) {
            (Some(commit), _) => commit.day.clone(),
            (None, Some(oldest)) => format!("before {}", oldest.day),
            (None, None) => "unknown".into(),
        }
    }

    pub fn language(&self) -> String {
        let language = self.evidence.project.language.clone();
        language.unwrap_or_else(|| "no code found".into())
    }

    pub fn size(&self) -> String {
        match self.evidence.project.size_kb {
            kb @ 0..1024 => format!("{kb} KB"),
            kb => format!("{} MB", kb / 1024),
        }
    }

    fn facts(&self) -> String {
        let project = &self.evidence.project;
        let stars = count(project.stars, "star");
        let issues = count(project.open_issues, "open issue");
        [stars, issues, self.language(), self.size()].join(", ")
    }

    pub fn licence(&self) -> &str {
        match self.evidence.project.licence.as_deref() {
            None => "no licence found",
            Some("NOASSERTION") => "licence not recognised",
            Some(licence) => licence,
        }
    }

    /// What people did in the last year, answered or not.
    pub fn demand(&self) -> String {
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

    pub fn setup(&self) -> String {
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

    /// Something changed since it was put on the shortlist.
    pub fn has_news(&self) -> bool {
        let news = self.news.as_deref();
        news.is_some_and(|news| !news.starts_with(crate::kept::NO_NEWS))
    }

    /// Without what could not be read, a zero would be a claim.
    pub fn is_read(&self) -> bool {
        self.evidence.project.last_by_person().is_some() || self.evidence.problem.is_none()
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
                "url": page(&r.name),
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
            "verdict": verdict_id(self.decision.verdict),
            "reason": self.decision.reason,
            "description": project.description,
            "readme_opening": project.opening,
            "found_under": self.tag,
            "since_kept": self.news,
            "aged": self.aged(),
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
            "active_branch": project.branch,
            "release": release,
            "readme_notice": project.notice.as_ref().map(|n| &n.quote),
            "readme_points_to": points_to,
            "successors": relatives(&self.decision.successors),
            "leads": relatives(&self.decision.leads),
            "issues": issues,
            "owner_asks": project.ask.as_ref().map(|ask| json!({
                "quote": ask.quote,
                "day": ask.issue.as_ref().map(|(day, _)| day),
                "url": match &ask.issue {
                    Some((_, number)) => format!("{}/issues/{number}", self.url()),
                    None => self.url(),
                },
            })),
            "owner_last_seen": self.evidence.owner_seen.as_ref().map(|(name, day)| {
                json!({ "day": day, "project": name.to_string(), "url": page(name) })
            }),
            "most_wanted": self.evidence.wishes.iter().map(|wish| json!({
                "number": wish.number, "title": wish.title, "votes": wish.votes,
                "url": format!("{}/issues/{}", self.url(), wish.number),
            })).collect::<Vec<_>>(),
            "package": self.evidence.usage.as_ref().map(|usage| json!({
                "registry": usage.package.registry.name(),
                "name": usage.package.name,
                "url": usage.package.registry.page(&usage.package.name),
                "downloads": usage.downloads.map(|d| d.count),
                "downloads_period": usage.downloads.map(|d| match d.period {
                    Period::Month => "month",
                    Period::NinetyDays => "90_days",
                    Period::Ever => "ever",
                }),
                "deprecated": usage.deprecated,
            })),
            "commits_by_year": project.years.iter().map(|(year, count)| json!({
                "year": year, "commits": count,
            })).collect::<Vec<_>>(),
            "created": project.created,
            "contributors": project.people,
            "fully_read": self.evidence.problem.is_none(),
        })
    }

    pub fn markdown(&self) -> String {
        let project = &self.evidence.project;
        let name = self.name();
        let mut out = format!(
            "## [{name}](https://github.com/{name})\n\n**{}.** {}\n\n",
            label(self.decision.verdict),
            escape(&self.decision.reason)
        );
        let about = project.about();
        if !about.is_empty() {
            let _ = writeln!(out, "{}\n", escape(&about));
        }
        if let Some(ask) = &project.ask {
            let place = match &ask.issue {
                Some((day, n)) => format!("[issue {n}]({}/issues/{n}), {day}", self.url()),
                None => "in its README".into(),
            };
            let _ = writeln!(
                out,
                "- The owner asks: \"{}\" ({place})",
                escape(&ask.quote)
            );
        }
        if let Some(usage) = &self.evidence.usage {
            let package = &usage.package;
            let link = package.registry.page(&package.name);
            let name = format!("{} {}", package.registry.name(), package.name);
            if let Some(count) = usage.downloads {
                let _ = writeln!(out, "- {} ([{}]({link}))", downloads(count), escape(&name));
            }
            if let Some(why) = &usage.deprecated {
                let _ = writeln!(out, "- {} says: {}", package.registry.name(), escape(why));
            }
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
        for wish in &self.evidence.wishes {
            let link = format!("{}/issues/{}", self.url(), wish.number);
            let title = escape(&wish.title);
            let _ = writeln!(out, "- Wanted by {} people: [{title}]({link})", wish.votes);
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

/// One row for each, for a README or an issue.
pub fn table(items: &[Item]) -> String {
    let mut out = String::from(
        "| Project | Stars | Last commit | Downloads | |\n| --- | ---: | --- | ---: | --- |\n",
    );
    for item in items {
        let project = &item.evidence.project;
        let used = item.evidence.usage.as_ref();
        let used = used.and_then(|usage| Some((usage, usage.downloads?)));
        let used = used.map_or(String::new(), |(usage, count)| {
            let link = usage.package.registry.page(&usage.package.name);
            format!("[{}]({link})", downloads(count).replace(" downloads", ""))
        });
        let ask = project.ask.as_ref();
        // One with a successor no longer needs anyone.
        let ask = ask.filter(|_| item.decision.verdict == Verdict::OwnerAsks);
        let what = match ask {
            Some(ask) => {
                let quote = escape(&shorten(&ask.quote, 100));
                match &ask.issue {
                    Some((day, n)) => format!("[\"{quote}\"]({}/issues/{n}), {day}", item.url()),
                    None => format!("\"{quote}\", in its README"),
                }
            }
            None => escape(&item.decision.reason),
        };
        let about = escape(&shorten(&project.about(), 110));
        let _ = writeln!(
            out,
            "| [{}]({})<br>{about} | {} | {} | {used} | {what} |",
            escape(&item.name()),
            item.url(),
            short_number(project.stars),
            item.last_day().unwrap_or("unknown"),
        );
    }
    out
}

/// A report on all of them.
pub fn markdown(items: &[Item]) -> String {
    let list: Vec<String> = items.iter().map(Item::markdown).collect();
    list.join("\n")
}

pub fn label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::OwnerAsks => "Owner asks for a maintainer",
        Verdict::WorthALook => "Worth a look",
        Verdict::NoClearLicence => "No clear licence",
        Verdict::MovedOn => "Moved on",
        Verdict::StillActive => "Still active",
        Verdict::Unclear => "Unclear",
    }
}

pub fn verdict_id(verdict: Verdict) -> String {
    label(verdict).to_lowercase().replace(' ', "_")
}

/// The verdict with this name in the JSON.
pub fn verdict_of(id: &str) -> Option<Verdict> {
    [
        Verdict::OwnerAsks,
        Verdict::WorthALook,
        Verdict::NoClearLicence,
        Verdict::MovedOn,
        Verdict::StillActive,
        Verdict::Unclear,
    ]
    .into_iter()
    .find(|verdict| verdict_id(*verdict) == id)
}

/// The tie with this name in the JSON.
pub fn tie_of(id: &str, ahead: Option<u64>) -> Option<Tie> {
    [
        Tie::ReadmePoints,
        Tie::Original,
        Tie::SameHistory,
        Tie::Fork { ahead },
        Tie::NamesIt,
    ]
    .into_iter()
    .find(|tie| tie_id(*tie) == id)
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
pub fn is_notable(r: &Relative) -> bool {
    let has_work = matches!(r.tie, Tie::Fork { ahead: Some(ahead) } if ahead >= 10);
    r.stars >= 5 || has_work
}

pub fn describe(r: &Relative) -> String {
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

/// The project's page on GitHub. Most terminals let you open it with a click.
pub fn page(name: &impl std::fmt::Display) -> String {
    format!("https://github.com/{name}")
}

pub fn count(number: u64, what: &str) -> String {
    format!("{number} {what}{}", if number == 1 { "" } else { "s" })
}

/// Text from GitHub must not move the cursor, change colours or reverse the
/// text around it.
pub fn clean(text: &str) -> String {
    let is_hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{061c}' | '\u{feff}')
    };
    // Emoji made of several characters are as wide as each terminal likes, which
    // leaves letters of the last screen behind. Alone, all agree on the first.
    let is_joiner = |c: &char| {
        matches!(c, '\u{200d}' | '\u{20e3}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f3fb}'..='\u{1f3ff}')
    };
    text.chars()
        .filter(|c| !is_joiner(c))
        .map(|c| if is_hidden(c) { ' ' } else { c })
        .collect()
}

/// For Markdown: no links, HTML or tables from outside, and no `@name`, which
/// would notify that person when the report is pasted on GitHub.
pub fn escape(text: &str) -> String {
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
    use crate::view;

    #[test]
    fn outside_text_stays_text() {
        assert_eq!(clean("a\x1b[31m\nb\u{202e}c"), "a [31m b c");
        assert_eq!(
            clean("\u{26a0}\u{fe0f} 1\u{fe0f}\u{20e3} x"),
            "\u{26a0} 1 x"
        );
        assert_eq!(
            escape("@me <b> [x](y) #1"),
            "@<!-- -->me \\<b\\> \\[x\\](y) \\#1"
        );
    }

    fn plain(lines: &[view::Line]) -> String {
        let text = |line: &view::Line| line.iter().map(|(_, text)| text.as_str()).collect();
        lines.iter().map(text).collect::<Vec<String>>().join("\n")
    }

    #[test]
    fn says_what_the_age_of_code_means() {
        use crate::verdict::{Commit, Project, decide};
        let aged = |language: &str, day: &str| {
            let commit = Commit {
                sha: "a".into(),
                day: day.into(),
                title: "t".into(),
                is_bot: false,
            };
            let evidence = Evidence {
                project: Project {
                    language: Some(language.into()),
                    commits: vec![commit],
                    ..Project::default()
                },
                ..Evidence::default()
            };
            Item {
                decision: decide(&evidence, "2025-12-08"),
                evidence,
                tag: None,
                news: None,
                rank: 0,
                today: "2026-12-31".into(),
            }
            .aged()
        };
        assert!(aged("PHP", "2013-05-01").unwrap().contains("PHP 7"));
        assert!(aged("PHP", "2016-05-01").unwrap().contains("PHP 8"));
        assert!(aged("Python", "2012-05-01").unwrap().contains("Python 2"));
        for (language, day) in [
            ("PHP", "2022-01-01"),
            ("Python", "2016-01-01"),
            ("C++", "2009-01-01"),
        ] {
            assert_eq!(aged(language, day), None);
        }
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
            tag: Some("crm".into()),
            news: None,
            rank: 0,
            today: "2026-12-08".into(),
        };
        let list = plain(&view::list(std::slice::from_ref(&item), &[], 100));
        assert!(list.contains("https://github.com/old/tool"), "{list}");
        assert!(
            list.contains("now at https://github.com/new/tool"),
            "{list}"
        );
        let detail = plain(&view::detail(&item, 100));
        assert!(detail.contains("https://github.com/old/tool"), "{detail}");
        assert!(detail.contains("6 years 11 months ago"), "{detail}");
        let json = item.json();
        assert_eq!(json["url"], "https://github.com/old/tool");
        assert_eq!(json["successors"][0]["url"], "https://github.com/new/tool");
    }
}
