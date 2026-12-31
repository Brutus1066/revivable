//! The list of owners who ask for a maintainer, as `wanted --json` wrote it.
//! One is made every Monday and published, so that `wanted` also works without
//! a GitHub login.

use crate::collect::Filter;
use crate::date::day_of;
use crate::name::Name;
use crate::registry::{Downloads, Package, Period, Registry, Usage, Web};
use crate::report::{Item, tie_of, verdict_of};
use crate::verdict::{
    Ask, Commit, Decision, Demand, Evidence, Project, Question, Relative, Setup, Tally, Wish,
};
use serde_json::Value;
use std::path::PathBuf;

/// The newest public list. Its folder also has the same as a page to read.
pub const PUBLIC: &str =
    "https://raw.githubusercontent.com/Brutus1066/revivable/wanted/wanted.json";

/// Where a list comes from.
pub enum Place {
    Public(Box<dyn Web + Send>),
    File(PathBuf),
}

pub struct List {
    /// The day it was made.
    pub made: String,
    pub items: Vec<Item>,
}

impl Place {
    pub fn read(&self) -> Result<List, String> {
        let value = match self {
            Self::Public(web) => web
                .get(PUBLIC)
                .and_then(|found| found.ok_or_else(|| "it is not there".into()))
                .map_err(|e| format!("could not get the weekly list: {e}"))?,
            Self::File(path) => {
                let wrong = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
                let text = std::fs::read(path).map_err(|e| wrong(&e))?;
                serde_json::from_slice(&text).map_err(|e| wrong(&e))?
            }
        };
        List::parse(&value)
            .ok_or_else(|| "this is not a list made by revivable wanted --json".into())
    }
}

impl List {
    fn parse(value: &Value) -> Option<Self> {
        let made = day(&value["made"])?;
        let projects = value["projects"].as_array()?;
        // One that a newer revivable describes in another way must not hide the rest.
        let items: Vec<Item> = projects.iter().filter_map(|p| item(p, &made)).collect();
        (projects.is_empty() || !items.is_empty()).then_some(Self { made, items })
    }

    /// The languages in it, each once.
    pub fn languages(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .items
            .iter()
            .filter_map(|item| item.evidence.project.language.clone())
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        names
    }

    pub fn keep(&mut self, filter: &Filter) {
        let language = filter.language.as_ref().map(|name| name.trim());
        self.items.retain(|item| {
            let project = &item.evidence.project;
            let asked = project.ask.as_ref().and_then(|ask| ask.issue.as_ref());
            project.stars >= filter.min_stars
                && asked.is_none_or(|(day, _)| *day >= filter.day)
                && language.is_none_or(|wanted| {
                    let own = project.language.as_deref().unwrap_or("");
                    own.eq_ignore_ascii_case(wanted)
                })
        });
    }
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn day(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|day| day.len() == 10)
        .and_then(day_of)
}

fn name(value: &Value) -> Option<Name> {
    let (owner, repo) = value.as_str()?.split_once('/')?;
    Name::new(owner, repo)
}

fn each<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    let list = value.as_array().map_or(&[][..], Vec::as_slice);
    list.iter().filter_map(read).collect()
}

fn tally(value: &Value) -> Tally {
    Tally {
        count: value["count"].as_u64().unwrap_or(0),
        is_more: value["or_more"] == true,
    }
}

fn relative(value: &Value) -> Option<Relative> {
    Some(Relative {
        name: name(&value["name"])?,
        stars: value["stars"].as_u64()?,
        is_archived: false,
        day: day(&value["last_commit"]),
        tie: tie_of(value["tie"].as_str()?, value["commits_ahead"].as_u64())?,
    })
}

fn usage(value: &Value) -> Option<Usage> {
    let period = match value["downloads_period"].as_str() {
        Some("month") => Some(Period::Month),
        Some("90_days") => Some(Period::NinetyDays),
        Some("ever") => Some(Period::Ever),
        _ => None,
    };
    let count = value["downloads"].as_u64();
    let registry = Registry::from_name(value["registry"].as_str()?)?;
    Some(Usage {
        package: Package::new(registry, value["name"].as_str()?)?,
        downloads: count
            .zip(period)
            .map(|(count, period)| Downloads { count, period }),
        deprecated: text(&value["deprecated"]),
    })
}

fn ask(value: &Value) -> Option<Ask> {
    let number = || {
        value["url"]
            .as_str()?
            .rsplit_once("/issues/")?
            .1
            .parse()
            .ok()
    };
    Some(Ask {
        quote: text(&value["quote"])?,
        issue: day(&value["day"]).and_then(|day| Some((day, number()?))),
    })
}

/// The reverse of `Item::json`.
fn item(value: &Value, today: &str) -> Option<Item> {
    let last = &value["last_commit_by_person"];
    let release = &value["release"];
    let (year, has) = (&value["last_year"], &value["has"]);
    let is_web = |page: &String| page.starts_with("https://") || page.starts_with("http://");
    let project = Project {
        name: Some(name(&value["name"])?),
        description: text(&value["description"]).unwrap_or_default(),
        opening: text(&value["readme_opening"]),
        stars: value["stars"].as_u64()?,
        open_issues: value["open_issues"].as_u64().unwrap_or(0),
        size_kb: value["size_kb"].as_u64().unwrap_or(0),
        language: text(&value["language"]),
        licence: text(&value["licence"]),
        is_archived: value["archived"] == true,
        homepage: text(&value["website"]).filter(is_web),
        topics: each(&value["topics"], text),
        demand: Demand {
            issues: tally(&year["issues"]),
            pulls: tally(&year["pull_requests"]),
            forks: tally(&year["forks"]),
        },
        setup: Setup {
            tests: has["tests"] == true,
            ci: has["automatic_checks"] == true,
            container: has["docker"] == true,
        },
        created: day(&value["created"]),
        branch: text(&value["active_branch"]),
        people: value["contributors"].as_u64().unwrap_or(0),
        ask: ask(&value["owner_asks"]),
        years: each(&value["commits_by_year"], |year| {
            let number = u32::try_from(year["year"].as_u64()?).ok()?;
            let is_year = (1970..2200).contains(&number);
            is_year.then_some((number, year["commits"].as_u64()?))
        }),
        commits: day(&last["day"])
            .map(|day| Commit {
                sha: text(&last["sha"]).unwrap_or_default(),
                day,
                title: text(&last["title"]).unwrap_or_default(),
                is_bot: false,
            })
            .into_iter()
            .collect(),
        release: day(&release["day"]).zip(text(&release["tag"])),
        notice: text(&value["readme_notice"]).map(|quote| crate::notice::Notice {
            quote,
            moved_to: each(&value["readme_points_to"], name),
            moved_away: false,
        }),
        ..Project::default()
    };
    let owner = &value["owner_last_seen"];
    let evidence = Evidence {
        project,
        questions: each(&value["issues"], |issue| {
            Some(Question {
                number: issue["number"].as_u64()?,
                title: text(&issue["title"])?,
                day: day(&issue["day"])?,
            })
        }),
        wishes: each(&value["most_wanted"], |wish| {
            Some(Wish {
                number: wish["number"].as_u64()?,
                title: text(&wish["title"])?,
                votes: wish["votes"].as_u64()?,
            })
        }),
        owner_seen: name(&owner["project"]).zip(day(&owner["day"])),
        usage: usage(&value["package"]),
        problem: (value["fully_read"] == false).then(|| "not everything could be read".into()),
        ..Evidence::default()
    };
    Some(Item {
        evidence,
        decision: Decision {
            verdict: verdict_of(value["verdict"].as_str()?)?,
            reason: text(&value["reason"])?,
            successors: each(&value["successors"], relative),
            leads: each(&value["leads"], relative),
        },
        tag: text(&value["found_under"]),
        news: text(&value["since_kept"]),
        rank: 0,
        today: today.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn full() -> Value {
        let tally = |n: u64| json!({ "count": n, "or_more": n > 9 });
        let relative = |tie: &str, ahead: Option<u64>| {
            json!({ "name": "new/home", "url": "https://github.com/new/home", "stars": 12,
                "last_commit": "2026-12-01", "tie": tie, "commits_ahead": ahead })
        };
        json!({
            "name": "ann/asks", "url": "https://github.com/ann/asks",
            "verdict": "owner_asks_for_a_maintainer", "reason": "The owner asks.",
            "description": "Does things", "readme_opening": "It does things.", "found_under": "cli", "since_kept": null,
            "aged": null, "website": "https://example.com", "topics": ["cli", "tool"],
            "last_year": { "issues": tally(3), "pull_requests": tally(20), "forks": tally(0) },
            "has": { "tests": true, "automatic_checks": false, "docker": true },
            "stars": 500, "open_issues": 7, "language": "C++", "size_kb": 900,
            "licence": "MIT",
            "licence_meaning": "free to use, change and sell, also in closed products",
            "archived": false,
            "last_commit_by_person": { "day": "2025-01-02", "title": "Fix it", "sha": "abc" },
            "release": { "day": "2024-02-03", "tag": "v1" },
            "readme_notice": "Looking for help", "readme_points_to": ["new/home"],
            "successors": [relative("readme_points_to_it", None)],
            "leads": [relative("fork", Some(11)), relative("fork", None),
                relative("same_history", None), relative("original", None),
                relative("names_this_project", None)],
            "issues": [{ "number": 4, "url": "https://github.com/ann/asks/issues/4",
                "day": "2025-03-04", "title": "Dead?" }],
            "owner_asks": { "quote": "Help wanted", "day": "2026-05-06",
                "url": "https://github.com/ann/asks/issues/9" },
            "owner_last_seen": { "day": "2026-07-08", "project": "ann/other",
                "url": "https://github.com/ann/other" },
            "most_wanted": [{ "number": 5, "title": "Dark mode", "votes": 33,
                "url": "https://github.com/ann/asks/issues/5" }],
            "package": { "registry": "npm", "name": "@ann/asks",
                "url": "https://www.npmjs.com/package/@ann/asks", "downloads": 1234,
                "downloads_period": "month", "deprecated": null },
            "commits_by_year": [{ "year": 2015, "commits": 8 }, { "year": 2016, "commits": 0 }],
            "created": "2015-01-01", "contributors": 3, "fully_read": true,
            "active_branch": "next",
        })
    }

    #[test]
    fn nothing_is_lost_on_the_way() {
        let first = full();
        assert_eq!(item(&first, "2026-12-23").unwrap().json(), first);
        let mut bare = full();
        for key in [
            "found_under",
            "website",
            "language",
            "licence",
            "licence_meaning",
            "last_commit_by_person",
            "release",
            "readme_notice",
            "owner_asks",
            "owner_last_seen",
            "package",
            "created",
            "active_branch",
        ] {
            bare[key] = Value::Null;
        }
        bare["readme_points_to"] = json!([]);
        bare["fully_read"] = json!(false);
        assert_eq!(item(&bare, "2026-12-23").unwrap().json(), bare);
        let mut in_readme = full();
        in_readme["owner_asks"]["day"] = Value::Null;
        in_readme["owner_asks"]["url"] = json!("https://github.com/ann/asks");
        assert_eq!(item(&in_readme, "2026-12-23").unwrap().json(), in_readme);
    }

    #[test]
    fn does_not_trust_the_file() {
        let list = |projects: Value| {
            List::parse(&json!({ "made": "2026-12-23", "projects": projects }))
                .map(|list| list.items.len())
        };
        assert_eq!(list(json!([])), Some(0));
        assert_eq!(list(json!([full(), { "name": "x" }])), Some(1));
        assert_eq!(list(json!([{ "name": "x" }])), None);
        assert_eq!(list(json!("no")), None);
        assert!(List::parse(&json!({ "made": "soon", "projects": [] })).is_none());
        let mut bad = full();
        bad["website"] = json!("javascript:alert(1)");
        bad["package"]["name"] = json!("../../x");
        let read = item(&bad, "2026-12-23").unwrap();
        assert_eq!(read.evidence.project.homepage, None);
        assert_eq!(read.evidence.usage, None);
        bad["name"] = json!("a/../b");
        assert!(item(&bad, "2026-12-23").is_none());
    }

    #[test]
    fn keeps_what_was_asked_for() {
        let count = |filter: Filter| {
            let mut list =
                List::parse(&json!({ "made": "2026-12-23", "projects": [full()] })).unwrap();
            assert_eq!(list.languages(), ["C++"]);
            list.keep(&filter);
            list.items.len()
        };
        let language = |name: &str| Filter {
            language: Some(name.into()),
            ..Filter::default()
        };
        assert_eq!(count(language("c++")), 1);
        assert_eq!(count(language("c")), 0);
        let stars = |min_stars| Filter {
            min_stars,
            ..Filter::default()
        };
        assert_eq!((count(stars(500)), count(stars(501))), (1, 0));
        let since = |day: &str| Filter {
            day: day.into(),
            ..Filter::default()
        };
        assert_eq!(count(since("2026-05-06")), 1);
        assert_eq!(count(since("2026-05-07")), 0);
    }
}
