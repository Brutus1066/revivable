//! The whole way from GitHub's answers to a verdict, with canned answers.

use revivable::collect::assess;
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
    fails_at: Option<&'static str>,
}

impl Graph for Fake {
    fn ask(&self, query: &str) -> Result<Answer, String> {
        if self.fails_at.is_some_and(|part| query.contains(part)) {
            return Err("cut off".into());
        }
        let data = if query.contains("p0:") {
            json!({ "p0": self.project })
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
            let topic = query.split("topic:\\\"").nth(i + 1).unwrap();
            let topic = topic.split('\\').next().unwrap();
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
    let mixed = search_kinds(&Topics, &kinds, &Filter::default(), 1000).unwrap();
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
    let is_osint = |i: usize| kinds[0].topics.contains(&mixed.found[i].1);
    assert!(is_osint(0) && !is_osint(1) && is_osint(2) && !is_osint(3));

    let few = search_kinds(&Topics, &kinds, &Filter::default(), 3).unwrap();
    assert_eq!(few.found.len(), 3);
}
