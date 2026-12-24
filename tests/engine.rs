//! Whole requests with canned answers from GitHub and the package registries.

use revivable::collect::Filter;
use revivable::engine::{Engine, Request, Sort};
use revivable::github::{Answer, Graph};
use revivable::mcp;
use revivable::name::Name;
use revivable::registry::Web;
use revivable::saved::{PUBLIC, Place};
use revivable::verdict::Verdict;
use serde_json::{Value, json};

struct GitHub;

fn project(name: &str) -> Value {
    let (day, readme) = match name {
        "ann/asks" => ("2020-01-01", "# asks\n\nWe are looking for a maintainer."),
        "bob/words" => ("2020-01-01", "# words\n\nNot looking for a maintainer."),
        "eve/quiet" => ("2019-05-05", "# quiet\n\nA | tool for @someone <b>"),
        _ => ("2026-12-01", "# alive"),
    };
    let commit = json!({
        "oid": "abc", "committedDate": format!("{day}T00:00:00Z"),
        "messageHeadline": "x", "author": { "name": "Ann", "user": null },
    });
    json!({
        "nameWithOwner": name, "licenseInfo": { "spdxId": "MIT" }, "stargazerCount": 200,
        "description": "Has a | in it, and @someone",
        "defaultBranchRef": { "name": "main", "target": { "history": {
            "pageInfo": { "hasNextPage": false }, "nodes": [commit] } } },
        "k0": { "text": format!("{{\"name\":\"{}\"}}", name.split('/').next_back().unwrap()) },
        "m0": { "text": readme },
    })
}

impl Graph for GitHub {
    fn ask(&self, query: &str) -> Result<Answer, String> {
        let mut data = json!({});
        if query.contains("issues: search(type: ISSUE, first: 100") {
            let issue = |name: &str, association: &str, title: &str| {
                json!({ "number": 7, "title": title, "createdAt": "2026-05-05T00:00:00Z",
                    "state": "OPEN", "authorAssociation": association,
                    "repository": { "nameWithOwner": name, "stargazerCount": 500, "isPrivate": false } })
            };
            data["issues"]["nodes"] = json!([
                issue("dan/issue", "OWNER", "Looking for a maintainer"),
                issue("fay/visitor", "NONE", "Looking for a maintainer"),
                issue("gus/other", "OWNER", "Maintainer decisions needed"),
            ]);
        } else if query.contains("projects: search(type: REPOSITORY") {
            let repo = |name: &str| {
                json!({ "nameWithOwner": name, "stargazerCount": 200, "description": "",
                    "primaryLanguage": { "name": "Rust" } })
            };
            data["projects"]["nodes"] = json!([repo("ann/asks"), repo("bob/words")]);
        } else if query.contains("a0: search(") {
            if query.contains("repo:joe/alive ") {
                let issue = |number: u64, day: &str, association: &str, title: &str| {
                    json!({ "number": number, "title": title, "state": "OPEN",
                        "createdAt": format!("{day}T00:00:00Z"), "authorAssociation": association })
                };
                data["a0"]["nodes"] = json!([
                    issue(3, "2026-12-02", "NONE", "Looking for a maintainer"),
                    issue(2, "2026-11-09", "OWNER", "Looking for Maintainer"),
                    issue(1, "2024-01-01", "OWNER", "Looking for maintainers"),
                ]);
            }
        } else if query.contains("t0:") {
            assert!(query.contains("ann") && query.contains("bob") && !query.contains("dan"));
            data["t0"] = project("ann/asks");
            data["t1"] = project("bob/words");
        } else if query.contains("p0:") {
            for i in 0..3 {
                let Some(part) = query.split(&format!("p{i}: repository(owner: \"")).nth(1) else {
                    continue;
                };
                let mut words = part.split('"');
                let owner = words.next().unwrap();
                let name = words.nth(1).unwrap();
                data[format!("p{i}")] = project(&format!("{owner}/{name}"));
            }
        }
        Ok(Answer {
            data,
            problem: None,
        })
    }
}

struct Registries;

impl Web for Registries {
    fn get(&self, url: &str) -> Result<Option<Value>, String> {
        let home = |name: &str| json!({ "repository": { "url": format!("git+https://github.com/{name}.git") } });
        Ok(match url {
            "https://registry.npmjs.org/quiet/latest" => Some(home("eve/quiet")),
            "https://registry.npmjs.org/alive/latest" => Some(home("joe/alive")),
            "https://registry.npmjs.org/homeless/latest" => Some(json!({})),
            // Someone else's package with the same name.
            "https://registry.npmjs.org/asks/latest" => Some(home("someone/asks")),
            "https://registry.npmjs.org/broken/latest" => return Err("status 500".into()),
            _ if url.starts_with("https://api.npmjs.org/") => Some(json!({ "downloads": 1234 })),
            _ => None,
        })
    }
}

fn engine() -> Engine {
    Engine::with(
        Box::new(GitHub),
        Some(Box::new(Registries)),
        "2026-12-23".into(),
    )
}

#[test]
fn wanted_keeps_only_real_requests() {
    let request = Request::Wanted {
        filter: Filter {
            min_stars: 100,
            day: "2024-12-23".into(),
            ..Filter::default()
        },
        skip: 0,
        limit: 10,
    };
    let outcome = engine().run(&request, Sort::Stars, &|_| {}).unwrap();
    let names: Vec<String> = outcome.items.iter().map(|item| item.name()).collect();
    assert_eq!(names, ["dan/issue", "ann/asks"]);
    let verdicts = outcome.items.iter().map(|item| item.decision.verdict);
    assert!(verdicts.into_iter().all(|v| v == Verdict::OwnerAsks));
    assert_eq!(outcome.next, None);
    // The npm package "asks" belongs to another project.
    assert_eq!(outcome.items[1].evidence.usage, None);
    let table = revivable::report::table(&outcome.items);
    assert!(
        table.contains("(https://github.com/dan/issue/issues/7), 2026-05-05"),
        "{table}"
    );
    for row in table.lines() {
        assert_eq!(row.replace("\\|", "").matches('|').count(), 6, "{row}");
        assert!(!row.contains(" @someone"), "{row}");
    }
}

/// As Jake-Shadle/xwin did in 2026: recent commits, and an issue that asks.
#[test]
fn check_finds_the_request_of_a_living_project() {
    let name = Name::parse("joe/alive").unwrap();
    let request = Request::Check(vec![name]);
    let outcome = engine().run(&request, Sort::Wanted, &|_| {}).unwrap();
    let item = &outcome.items[0];
    assert_eq!(item.decision.verdict, Verdict::OwnerAsks);
    let ask = item.evidence.project.ask.as_ref().unwrap();
    assert_eq!(ask.issue, Some(("2026-11-09".into(), 2)));
}

#[test]
fn deps_shows_what_needs_a_look_and_what_was_not_checked() {
    let folder = tempfile::tempdir().unwrap();
    let request = |limit| Request::Deps {
        folder: folder.path().into(),
        limit,
    };
    let error = engine()
        .run(&request(9), Sort::Wanted, &|_| {})
        .err()
        .unwrap();
    assert!(error.contains("no package file"), "{error}");
    let file = r#"{"dependencies":{"alive":"1","broken":"1","homeless":"1","quiet":"1"}}"#;
    std::fs::write(folder.path().join("package.json"), file).unwrap();
    let outcome = engine().run(&request(9), Sort::Wanted, &|_| {}).unwrap();
    assert_eq!(outcome.items.len(), 1);
    assert_eq!(outcome.items[0].name(), "eve/quiet");
    let usage = outcome.items[0].evidence.usage.as_ref().unwrap();
    assert_eq!(usage.downloads.unwrap().count, 1234);
    assert!(outcome.is_partial);
    assert_eq!(outcome.more["active"], 1);
    assert_eq!(
        outcome.more["without_github_project"],
        json!(["npm homeless"])
    );
    assert_eq!(outcome.more["not_checked"], json!(["npm broken"]));
    let outcome = engine().run(&request(1), Sort::Wanted, &|_| {}).unwrap();
    assert!(outcome.is_partial && outcome.items.is_empty());
}

#[test]
fn an_ai_tool_can_ask() {
    let ask = |id: u64, tool: &str, arguments: Value| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": tool, "arguments": arguments } })
        .to_string()
    };
    let lines = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#.into(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.into(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.into(),
        ask(3, "check", json!({ "repo": "eve/quiet" })),
        ask(4, "brief", json!({ "repo": "https://github.com/eve/quiet" })),
        ask(5, "check", json!({ "repo": "../etc" })),
        ask(6, "delete", json!({})),
        r#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#.into(),
    ];
    let mut output = Vec::new();
    mcp::serve(&engine(), lines.join("\n").as_bytes(), &mut output).unwrap();
    let text = String::from_utf8(output).unwrap();
    let answers: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    // The notification gets no answer.
    let ids: Vec<u64> = answers
        .iter()
        .map(|answer| answer["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-11-25");
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    assert!(
        tools
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == true)
    );
    let text = |i: usize| answers[i]["result"]["content"][0]["text"].as_str().unwrap();
    let check: Value = serde_json::from_str(text(2)).unwrap();
    assert_eq!(check["package"]["downloads"], 1234);
    assert!(text(3).starts_with("# Reviving eve/quiet") && text(3).contains("2019-05-05"));
    assert_eq!(answers[4]["result"]["isError"], true);
    assert_eq!(answers[5]["result"]["isError"], true);
    assert_eq!(answers[6]["error"]["code"], -32601);
}

/// The public list, as the weekly job would have made it from the answers above.
struct Published(Value);

impl Web for Published {
    fn get(&self, url: &str) -> Result<Option<Value>, String> {
        assert_eq!(url, PUBLIC);
        Ok(Some(self.0.clone()))
    }
}

#[test]
fn the_weekly_list_says_the_same_as_github() {
    let request = |language: Option<&str>, skip, limit| Request::Wanted {
        filter: Filter {
            language: language.map(str::to_string),
            min_stars: 100,
            day: "2024-12-23".into(),
            ..Filter::default()
        },
        skip,
        limit,
    };
    let live = engine()
        .run(&request(None, 0, 10), Sort::Stars, &|_| {})
        .unwrap();
    let mut json = live.more.clone();
    json["projects"] = live.items.iter().map(|item| item.json()).collect();
    let published = || Box::new(Published(json.clone()));
    let away = engine().with_saved(Place::Public(published()));
    let saved = away
        .run(&request(None, 0, 10), Sort::Stars, &|_| {})
        .unwrap();
    let table = revivable::report::table;
    assert_eq!(table(&saved.items), table(&live.items));
    assert_eq!(saved.next, None);

    let first = away
        .run(&request(None, 0, 1), Sort::Stars, &|_| {})
        .unwrap();
    assert_eq!((first.items.len(), first.next), (1, Some(1)));
    let last = away
        .run(&request(None, 1, 1), Sort::Stars, &|_| {})
        .unwrap();
    assert_eq!((last.items.len(), last.next), (1, None));
    let none = away
        .run(&request(Some("cobol"), 0, 9), Sort::Stars, &|_| {})
        .unwrap();
    assert!(none.items.is_empty() && none.notes[1].starts_with("Its languages"));
}

#[test]
fn without_a_login_the_rest_says_what_to_do() {
    let request = Request::Deps {
        folder: "/does/not/matter".into(),
        limit: 1,
    };
    let error = Engine::without_login().run(&request, Sort::Wanted, &|_| {});
    assert!(error.err().unwrap().contains("gh auth login"));
}
