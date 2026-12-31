//! The whole way from GitHub's answers to a verdict, with canned answers.

use revivable::collect::{Filter, assess};
use revivable::github::{Answer, Graph};
use revivable::name::Name;
use revivable::verdict::{Decision, Verdict, decide};
use serde_json::{Value, json};

const SINCE: &str = "2025-12-08";

/// One quiet project `old/tool`, and one other repository.
struct Fake {
    project: Value,
    other: Value,
    ahead: Value,
    branches: Value,
    fails_at: Option<&'static str>,
}

impl Graph for Fake {
    fn ask(&self, query: &str) -> Result<Answer, String> {
        if self.fails_at.is_some_and(|part| query.contains(part)) {
            return Err("cut off".into());
        }
        let data = if query.contains("p0:") {
            json!({ "p0": self.project })
        } else if query.contains("b: repository") {
            json!({ "b": { "defaultBranchRef": { "name": "main" },
                "refs": { "nodes": self.branches } } })
        } else if query.contains("w0:") {
            // From 2008 until the year of the answer.
            assert!(query.contains("y2008:") && query.contains("y2026:"));
            assert!(!query.contains("y2027:"));
            let years = (2008..=2026).map(|year| {
                let count = u64::from(year == 2012) * 7 + u64::from(year == 2014);
                (format!("y{year}"), json!({ "totalCount": count }))
            });
            let years: serde_json::Map<String, Value> = years.collect();
            json!({ "w0": { "place": { "target": years } } })
        } else if query.contains("same:") {
            json!({
                "project": { "stars": { "nodes": [] }, "recent": { "nodes": [] } },
                "same": { "nodes": [{ "nameWithOwner": "new/tool" }] },
                "issues": { "nodes": [] },
            })
        } else if query.contains("c0:") {
            json!({ "c0": self.other })
        } else if query.contains("compare(headRef: \"new:main\")") {
            json!({ "p": { "defaultBranchRef": { "a0": { "aheadBy": self.ahead } } } })
        } else {
            panic!("unexpected query: {query}");
        };
        Ok(Answer {
            data,
            problem: None,
        })
    }
}

fn branch(day: &str) -> Value {
    let commit = json!({
        "oid": "abc", "committedDate": format!("{day}T00:00:00Z"),
        "messageHeadline": "x", "author": { "name": "Ann", "user": null },
    });
    json!({ "name": "main", "target": { "history": {
        "pageInfo": { "hasNextPage": false }, "nodes": [commit],
    } } })
}

fn fake() -> Fake {
    Fake {
        project: json!({
            "nameWithOwner": "old/tool", "licenseInfo": { "spdxId": "MIT" },
            "defaultBranchRef": branch("2020-01-01"),
        }),
        other: json!({
            "nameWithOwner": "new/tool", "isPrivate": false, "isFork": false,
            "stargazerCount": 50, "defaultBranchRef": branch("2026-11-01"),
        }),
        ahead: Value::Null,
        branches: json!([]),
        fails_at: None,
    }
}

fn run(fake: &Fake) -> Decision {
    let name = Name::parse("old/tool").unwrap();
    let found = assess(fake, &[name], SINCE).unwrap();
    decide(found[0].as_ref().unwrap(), SINCE)
}

#[test]
fn the_same_name_alone_is_nothing() {
    let decision = run(&fake());
    assert_eq!(decision.verdict, Verdict::WorthALook);
    assert!(decision.leads.is_empty());
}

#[test]
fn shared_commits_prove_a_successor() {
    let mut fake = fake();
    fake.other["h0"] = json!({ "oid": "abc" });
    assert_eq!(run(&fake).verdict, Verdict::MovedOn);
    // Forks share storage, so there the same answer proves nothing.
    fake.other["isFork"] = json!(true);
    fake.other["parent"] = json!({ "nameWithOwner": "someone/else" });
    assert_eq!(run(&fake).verdict, Verdict::WorthALook);
}

#[test]
fn work_on_another_branch_counts() {
    let side = |name: &str, author: &str, work: u64| {
        let mut side = branch("2026-12-01");
        side["name"] = json!(name);
        let history = &mut side["target"]["history"];
        history["totalCount"] = json!(work);
        history["nodes"][0]["oid"] = json!(name);
        history["nodes"][0]["author"]["name"] = json!(author);
        side
    };
    let look = |fake: &Fake| {
        let name = Name::parse("old/tool").unwrap();
        assess(fake, &[name], SINCE).unwrap().remove(0).unwrap()
    };
    let mut fake = fake();
    fake.branches = json!([
        side("fix-typo", "Ann", 2),
        side("development", "Ann", 900),
        side("dependabot/npm", "dependabot[bot]", 950),
        side("gh-pages", "Ann", 990),
    ]);
    // Nothing was pushed for a year, so nobody asks for the branches.
    fake.project["pushedAt"] = json!("2024-01-01T00:00:00Z");
    assert_eq!(run(&fake).verdict, Verdict::WorthALook);

    fake.project["pushedAt"] = json!("2026-12-01T00:00:00Z");
    let found = look(&fake);
    assert_eq!(found.project.branch.as_deref(), Some("development"));
    assert_eq!(found.project.last_by_person().unwrap().day, "2026-12-01");
    assert_eq!(found.project.commits.len(), 2);
    let decision = decide(&found, SINCE);
    assert_eq!(decision.verdict, Verdict::StillActive);
    assert!(decision.reason.contains("development"));

    // Bots and the website alone keep nothing alive.
    fake.branches = json!([
        side("dependabot/npm", "dependabot[bot]", 950),
        side("gh-pages", "Ann", 990),
    ]);
    assert_eq!(run(&fake).verdict, Verdict::WorthALook);
    // Not knowing is not the same as quiet.
    fake.fails_at = Some("b: repository");
    assert_eq!(run(&fake).verdict, Verdict::Unclear);
}

#[test]
fn private_repositories_stay_out() {
    let mut fake = fake();
    fake.other["h0"] = json!({ "oid": "abc" });
    fake.other["isPrivate"] = json!(true);
    let decision = run(&fake);
    assert_eq!(decision.verdict, Verdict::WorthALook);
    assert!(decision.successors.is_empty() && decision.leads.is_empty());
}

#[test]
fn forks_need_their_own_commits() {
    let mut fake = fake();
    fake.other["isFork"] = json!(true);
    fake.other["parent"] = json!({ "nameWithOwner": "Old/Tool" });
    for (ahead, verdict, leads) in [
        (json!(40), Verdict::MovedOn, 0),
        (json!(3), Verdict::WorthALook, 1),
        (json!(0), Verdict::WorthALook, 0),
        (Value::Null, Verdict::WorthALook, 1),
    ] {
        fake.ahead = ahead;
        let decision = run(&fake);
        assert_eq!((decision.verdict, decision.leads.len()), (verdict, leads));
    }
}

#[test]
fn commits_by_year_begin_with_the_first() {
    let name = Name::parse("old/tool").unwrap();
    let years = |fake: &Fake| {
        let found = assess(fake, std::slice::from_ref(&name), SINCE).unwrap();
        found[0].as_ref().unwrap().project.years.clone()
    };
    let mut fake = fake();
    let found = years(&fake);
    assert_eq!(found.len(), 15);
    assert_eq!(found[..3], [(2012, 7), (2013, 0), (2014, 1)]);
    // The rest stands without them.
    fake.fails_at = Some("w0:");
    assert!(years(&fake).is_empty());
    assert_eq!(run(&fake).verdict, Verdict::WorthALook);
}

#[test]
fn a_failed_request_is_unclear() {
    for part in ["same:", "c0:"] {
        let mut fake = fake();
        fake.fails_at = Some(part);
        assert_eq!(run(&fake).verdict, Verdict::Unclear, "{part}");
    }
}

#[test]
fn a_missing_repository_is_none() {
    let mut fake = fake();
    fake.project = Value::Null;
    let name = Name::parse("old/tool").unwrap();
    assert_eq!(assess(&fake, &[name], SINCE).unwrap(), [None]);
}

/// Answers every topic search with the same three repositories and one of the
/// topic's own.
struct Topics;

impl Graph for Topics {
    fn ask(&self, query: &str) -> Result<Answer, String> {
        let node = |name: &str, language: Value| json!({ "nameWithOwner": name, "description": "", "primaryLanguage": language });
        let rust = json!({ "name": "Rust" });
        let mut data = json!({});
        for i in 0..query.matches("search(").count() {
            let search = query.split("search(").nth(i + 1).unwrap();
            let topic = match search.split_once("topic:\\\"") {
                Some((_, rest)) => rest.split('\\').next().unwrap().to_string(),
                None => {
                    assert!(
                        search.contains(" in:name,description stars:>=1 "),
                        "{search}"
                    );
                    let words = search.split_once("query: \"").unwrap().1;
                    words.split_once(" in:").unwrap().0.replace(' ', "-")
                }
            };
            data[format!("t{i}")] = json!({ "nodes": [
                node("a/shared", rust.clone()),
                node(&format!("a/{topic}"), rust.clone()),
                node("a/awesome-things", rust.clone()),
                node("a/only-text", Value::Null),
            ] });
        }
        Ok(Answer {
            data,
            problem: None,
        })
    }
}

#[test]
fn find_mixes_kinds_and_topics() {
    use revivable::collect::{Filter, search_kinds};
    let kinds = ["osint", "business"].map(|name| revivable::kinds::parse(name).unwrap());
    let mixed = search_kinds(&Topics, &kinds, &Filter::default(), None, 1000).unwrap();
    let topics = kinds[0].topics.len() + kinds[1].topics.len();
    // The shared one comes once, and both lists are left out once.
    assert_eq!(mixed.found.len(), topics + 1);
    assert_eq!(mixed.left_out, 2);
    // Each keeps the topic it came from, and the kinds take turns.
    for (name, topic) in &mixed.found {
        assert!(
            name.repo == "shared" || name.repo == *topic,
            "{name} {topic}"
        );
    }
    let is_osint = |i: usize| kinds[0].topics.contains(&mixed.found[i].1.as_str());
    assert!(is_osint(0) && !is_osint(1) && is_osint(2) && !is_osint(3));

    let few = search_kinds(&Topics, &kinds, &Filter::default(), None, 3).unwrap();
    assert_eq!(few.found.len(), 3);
}

#[test]
fn old_projects_are_found_by_words() {
    use revivable::collect::{Filter, search_kinds};
    let kind = revivable::kinds::parse("trackers").unwrap();
    let mixed = search_kinds(&Topics, &[kind], &Filter::default(), None, 1000).unwrap();
    // Every search brings one of its own; "a/shared" is not about any of the words.
    let mut names: Vec<&str> = kind.topics.to_vec();
    let words: Vec<String> = kind.words.iter().map(|w| w.replace(' ', "-")).collect();
    names.extend(words.iter().map(String::as_str));
    names.push("shared");
    names.sort_unstable();
    names.dedup();
    let mut found: Vec<&str> = mixed
        .found
        .iter()
        .map(|(name, _)| name.repo.as_str())
        .collect();
    found.sort_unstable();
    assert_eq!(found, names);
    let by = |repo: &str| {
        &mixed
            .found
            .iter()
            .find(|(name, _)| name.repo == repo)
            .unwrap()
            .1
    };
    assert_eq!(by("tbdev"), "\"tbdev\"");
    assert_eq!(by("private-tracker"), "private-tracker");
}

/// One page of results for any search.
struct Page(Value);

impl Graph for Page {
    fn ask(&self, _: &str) -> Result<Answer, String> {
        Ok(Answer {
            data: json!({ "search": { "repositoryCount": 9, "nodes": self.0 } }),
            problem: None,
        })
    }
}

#[test]
fn a_search_prefers_what_a_project_says_about_itself() {
    let node = |name: &str, about: &str| json!({ "nameWithOwner": name, "description": about });
    let page = Page(json!([
        node("a/awesome-torrents", "A list of torrent trackers"),
        node("a/mentions", "A music player"),
        node("a/tracker", "Torrent tracker"),
    ]));
    let search = |filter: Filter, limit| {
        let found = revivable::collect::search(&page, &filter, limit).unwrap();
        let names: Vec<String> = found.names.iter().map(Name::to_string).collect();
        (names.join(" "), found.left_out, found.total)
    };
    let words = || Filter {
        words: Some("torrent tracker".into()),
        ..Filter::default()
    };
    assert_eq!(search(words(), 9), ("a/tracker a/mentions".into(), 1, 9));
    assert_eq!(search(words(), 1).0, "a/tracker");
    let raw = Filter {
        raw: Some("torrent".into()),
        ..Filter::default()
    };
    assert_eq!(search(raw, 9).0, "a/awesome-torrents a/mentions a/tracker");
}
