//! Gathers the evidence: first the projects, then names of possible
//! relatives, then what ties each of them to the project.

use crate::date::day_of;
use crate::github::Graph;
use crate::kinds::{Kind, is_reading, mix};
use crate::name::{Name, links};
use crate::notice;
use crate::verdict::{Commit, Demand, Evidence, Project, Question, Relative, Setup, Tally, Tie};
use serde_json::Value;
use std::fmt::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const COMMITS: usize = 50;
// GitHub gives up on a query after about ten seconds.
const PROJECTS_PER_QUERY: usize = 3;
const TOPICS_PER_QUERY: usize = 6;
/// How many of the newest issues, pull requests and forks to read.
const NEWEST: usize = 50;
const WORKERS: usize = 6;
const RELATIVES_PER_QUERY: usize = 15;
const MAX_RELATIVES: usize = 50;

const README: &str = r#"
  m0: object(expression: "HEAD:README.md") { ... on Blob { text } }
  m1: object(expression: "HEAD:readme.md") { ... on Blob { text } }
  m2: object(expression: "HEAD:README.rst") { ... on Blob { text } }
  m3: object(expression: "HEAD:README") { ... on Blob { text } }
  m4: object(expression: "HEAD:Readme.md") { ... on Blob { text } }"#;

/// A GraphQL string. JSON's escapes are valid there too.
fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn repository(alias: &str, name: &Name, fields: &str) -> String {
    let (owner, repo) = (quoted(&name.owner), quoted(&name.repo));
    format!("{alias}: repository(owner: {owner}, name: {repo}) {{ {fields} }}\n")
}

fn history(count: usize) -> String {
    format!(
        "defaultBranchRef {{ name target {{ ... on Commit {{ history(first: {count}) {{
           pageInfo {{ hasNextPage }}
           nodes {{ oid committedDate messageHeadline author {{ name user {{ login }} }} }}
         }} }} }} }}"
    )
}

/// What to look for on GitHub.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub words: Option<String>,
    pub language: Option<String>,
    pub licence: Option<String>,
    pub topic: Option<String>,
    pub min_stars: u64,
    pub max_size_kb: Option<u64>,
    /// Only archived projects, instead of only those that are not.
    pub is_archived: bool,
    /// Pushed since `day` rather than before it.
    pub is_active: bool,
    pub day: String,
}

impl Filter {
    pub fn query(&self) -> String {
        let mut query = String::new();
        if let Some(words) = &self.words {
            // Without `:` and quotes, words cannot become qualifiers.
            let words = words.replace([':', '"', '\\'], " ");
            let _ = write!(query, "{} in:name,description,readme ", words.trim());
        }
        let _ = write!(
            query,
            "stars:>={} pushed:{}{} is:public archived:{} sort:stars",
            self.min_stars,
            if self.is_active { ">=" } else { "<" },
            self.day,
            self.is_archived
        );
        for (key, value) in [
            ("language", &self.language),
            ("license", &self.licence),
            ("topic", &self.topic),
        ] {
            if let Some(value) = value {
                let _ = write!(query, " {key}:\"{}\"", value.replace(['"', '\\'], ""));
            }
        }
        if let Some(size) = self.max_size_kb {
            let _ = write!(query, " size:<={size}");
        }
        query
    }
}

/// The names of matching repositories, and how many there are in all.
pub fn search(
    graph: &dyn Graph,
    filter: &Filter,
    limit: usize,
) -> Result<(Vec<Name>, u64), String> {
    let query = format!(
        "{{ search(type: REPOSITORY, first: {}, query: {}) {{
           repositoryCount nodes {{ ... on Repository {{ nameWithOwner }} }}
         }} }}",
        limit.min(100),
        quoted(&filter.query())
    );
    let answer = graph.ask(&query)?;
    if let Some(problem) = answer.problem {
        return Err(format!("the search failed: {problem}"));
    }
    let found = &answer.data["search"];
    let total = found["repositoryCount"].as_u64().unwrap_or(0);
    Ok((names(&found["nodes"]), total))
}

/// What a search over several kinds brought back.
#[derive(Debug, Default)]
pub struct Mixed {
    /// Each with the topic it was found under.
    pub found: Vec<(Name, &'static str)>,
    /// Lists of links, courses and the like that were left out.
    pub left_out: usize,
}

/// The same search under every topic of the kinds, mixed so that each kind and
/// each topic gets its turn.
pub fn search_kinds(
    graph: &dyn Graph,
    kinds: &[&'static Kind],
    filter: &Filter,
    wanted: usize,
) -> Result<Mixed, String> {
    let topics: Vec<&'static str> = kinds.iter().flat_map(|k| k.topics).copied().collect();
    // Some are left out or found twice, and small topics run dry.
    let each = (wanted / topics.len().max(1) * 3 + 12).min(50);
    let batches: Vec<&[&'static str]> = topics.chunks(TOPICS_PER_QUERY).collect();
    let answers = at_once(&batches, |batch| search_topics(graph, batch, filter, each));
    let mut lists = Vec::new();
    let mut left_out: Vec<Name> = Vec::new();
    for answer in answers {
        for Topic { software, reading } in answer? {
            lists.push(software);
            left_out.extend(reading);
        }
    }
    let mut lists = lists.into_iter();
    let by_kind = kinds
        .iter()
        .map(|kind| mix(lists.by_ref().take(kind.topics.len()).collect()))
        .collect();
    let mut found: Vec<Tagged> = mix(by_kind);
    found.truncate(wanted);
    Ok(Mixed {
        found: found.into_iter().map(|t| (t.name, t.topic)).collect(),
        left_out: mix(vec![left_out]).len(),
    })
}

/// Two are the same when the name is, whatever topic they came from.
struct Tagged {
    name: Name,
    topic: &'static str,
}

impl PartialEq for Tagged {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// One topic's results: the software, and what is only for reading.
#[derive(Default)]
struct Topic {
    software: Vec<Tagged>,
    reading: Vec<Name>,
}

fn search_topics(
    graph: &dyn Graph,
    topics: &[&'static str],
    filter: &Filter,
    each: usize,
) -> Result<Vec<Topic>, String> {
    let parts: String = topics
        .iter()
        .enumerate()
        .map(|(i, topic)| {
            let filter = Filter {
                topic: Some((*topic).into()),
                ..filter.clone()
            };
            format!(
                "t{i}: search(type: REPOSITORY, first: {each}, query: {}) {{
                   nodes {{ ... on Repository {{ nameWithOwner description
                     primaryLanguage {{ name }}
                     repositoryTopics(first: 20) {{ nodes {{ topic {{ name }} }} }} }} }} }}\n",
                quoted(&filter.query())
            )
        })
        .collect();
    let answer = graph.ask(&format!("{{ {parts} }}"))?;
    if let Some(problem) = answer.problem {
        return Err(format!("the search failed: {problem}"));
    }
    let read = |(i, topic): (usize, &&'static str)| {
        let mut found = Topic::default();
        for node in list(&answer.data[format!("t{i}")]["nodes"]) {
            let Some(name) = name(&node["nameWithOwner"]) else {
                continue;
            };
            let description = node["description"].as_str().unwrap_or("");
            // Without any code there is no language.
            if node["primaryLanguage"]["name"].is_null()
                || is_reading(&name.repo, description, &topics_of(node))
            {
                found.reading.push(name);
            } else {
                found.software.push(Tagged { name, topic });
            }
        }
        found
    };
    Ok(topics.iter().enumerate().map(read).collect())
}

/// Runs the work on a few threads and keeps the order.
fn at_once<T: Sync, R: Send>(work: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS.min(work.len()) {
            scope.spawn(|| {
                while let Some(item) = {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    work.get(i).map(|item| (i, item))
                } {
                    let result = run(item.1);
                    done.lock()
                        .expect("no worker panics")
                        .push((item.0, result));
                }
            });
        }
    });
    let mut done = done.into_inner().expect("no worker panics");
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, result)| result).collect()
}

/// `None` for a repository that does not exist or is private.
pub fn assess(
    graph: &dyn Graph,
    wanted: &[Name],
    since: &str,
) -> Result<Vec<Option<Evidence>>, String> {
    let mut all = Vec::new();
    let batches: Vec<&[Name]> = wanted.chunks(PROJECTS_PER_QUERY).collect();
    for batch in at_once(&batches, |batch| projects(graph, batch, since)) {
        all.extend(batch?);
    }
    Ok(at_once(&all, |item| {
        let mut item = item.clone()?;
        find_relatives(graph, &mut item, since);
        Some(item)
    }))
}

fn find_relatives(graph: &dyn Graph, item: &mut Evidence, since: &str) {
    let project = &item.project;
    let pointed = project.notice.iter().flat_map(|n| n.moved_to.clone());
    let mut candidates: Vec<Name> = pointed.chain(project.parent.clone()).collect();
    let mut known_forks = Vec::new();
    if !project.is_lively(since) && !project.commits.is_empty() {
        let found = find_candidates(graph, item, since);
        candidates.extend(found.all);
        known_forks = found.forks;
    }
    let mut unique: Vec<Name> = Vec::new();
    for name in candidates {
        if item.project.name.as_ref() != Some(&name) && !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique.truncate(MAX_RELATIVES);
    let mut forks = Vec::new();
    for batch in unique.chunks(RELATIVES_PER_QUERY) {
        forks.extend(find_ties(graph, item, batch, &known_forks, since));
    }
    count_ahead(graph, item, &forks);
}

fn projects(
    graph: &dyn Graph,
    batch: &[Name],
    since: &str,
) -> Result<Vec<Option<Evidence>>, String> {
    let newest = format!("first: {NEWEST}, orderBy: {{ field: CREATED_AT, direction: DESC }}");
    let fields = format!(
        "nameWithOwner description stargazerCount isArchived diskUsage
         parent {{ nameWithOwner }} primaryLanguage {{ name }} licenseInfo {{ spdxId }}
         homepageUrl repositoryTopics(first: 20) {{ nodes {{ topic {{ name }} }} }}
         issues(states: OPEN) {{ totalCount }}
         newIssues: issues({newest}) {{ nodes {{ createdAt author {{ __typename login }} }} }}
         newPulls: pullRequests({newest}) {{ nodes {{ createdAt author {{ __typename login }} }} }}
         newForks: forks({newest}) {{ nodes {{ createdAt }} }}
         files: object(expression: \"HEAD:\") {{ ... on Tree {{ entries {{ name }} }} }}
         ci: object(expression: \"HEAD:.github/workflows\") {{ __typename }}
         releases(first: 1, orderBy: {{ field: CREATED_AT, direction: DESC }}) {{
           nodes {{ tagName publishedAt }}
         }}
         {} {README}",
        history(COMMITS)
    );
    let parts: String = batch
        .iter()
        .enumerate()
        .map(|(i, name)| repository(&format!("p{i}"), name, &fields))
        .collect();
    let answer = graph.ask(&format!("{{ {parts} }}"))?;
    let read = |(i, asked): (usize, &Name)| {
        let value = &answer.data[format!("p{i}")];
        if value.is_null() && answer.problem.is_none() {
            return None;
        }
        let mut project = project(value, since);
        project.name.get_or_insert_with(|| asked.clone());
        Some(Evidence {
            project,
            problem: answer.problem.clone(),
            ..Evidence::default()
        })
    };
    Ok(batch.iter().enumerate().map(read).collect())
}

fn project(value: &Value, since: &str) -> Project {
    let text = |value: &Value| value.as_str().map(str::to_string);
    let name = name(&value["nameWithOwner"]);
    let release = &value["releases"]["nodes"][0];
    // Some give their own page on GitHub, which is shown anyway.
    let homepage = text(&value["homepageUrl"])
        .and_then(web_address)
        .filter(|page| name.is_none() || links(page).first() != name.as_ref());
    let history = &value["defaultBranchRef"]["target"]["history"];
    Project {
        notice: name
            .as_ref()
            .and_then(|name| notice::find(readme(value), name)),
        name,
        description: text(&value["description"]).unwrap_or_default(),
        stars: value["stargazerCount"].as_u64().unwrap_or(0),
        open_issues: value["issues"]["totalCount"].as_u64().unwrap_or(0),
        size_kb: value["diskUsage"].as_u64().unwrap_or(0),
        language: text(&value["primaryLanguage"]["name"]),
        licence: text(&value["licenseInfo"]["spdxId"]),
        is_archived: value["isArchived"].as_bool().unwrap_or(false),
        homepage,
        topics: topics_of(value),
        demand: Demand {
            issues: tally(&value["newIssues"], since),
            pulls: tally(&value["newPulls"], since),
            forks: tally(&value["newForks"], since),
        },
        setup: setup(value),
        parent: self::name(&value["parent"]["nameWithOwner"]),
        commits: commits(value),
        has_more_commits: history["pageInfo"]["hasNextPage"]
            .as_bool()
            .unwrap_or(false),
        release: release["publishedAt"]
            .as_str()
            .and_then(day_of)
            .map(|day| (day, text(&release["tagName"]).unwrap_or_default())),
    }
}

fn topics_of(value: &Value) -> Vec<String> {
    list(&value["repositoryTopics"]["nodes"])
        .iter()
        .filter_map(|node| node["topic"]["name"].as_str())
        .map(str::to_string)
        .collect()
}

/// People leave out `https://`, and some write anything at all here.
fn web_address(text: String) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    match text.split_once("://") {
        Some(("http" | "https", rest)) => (!rest.is_empty()).then(|| text.into()),
        Some(_) => None,
        None => {
            (text.contains('.') && !text.contains([':', '@'])).then(|| format!("https://{text}"))
        }
    }
}

/// Those since `since` that no bot made. The nodes are newest first.
fn tally(value: &Value, since: &str) -> Tally {
    let nodes = list(&value["nodes"]);
    let is_new = |node: &&Value| {
        let day = node["createdAt"].as_str().and_then(day_of);
        day.is_some_and(|day| day.as_str() >= since)
    };
    let new: Vec<&Value> = nodes.iter().filter(is_new).collect();
    let by_people = new.iter().filter(|node| {
        let author = &node["author"];
        author["__typename"] != "Bot" && !author["login"].as_str().is_some_and(is_bot)
    });
    Tally {
        count: by_people.count() as u64,
        is_more: new.len() >= NEWEST,
    }
}

fn setup(value: &Value) -> Setup {
    let names: Vec<String> = list(&value["files"]["entries"])
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .map(str::to_ascii_lowercase)
        .collect();
    let has = |wanted: &[&str]| names.iter().any(|name| wanted.contains(&name.as_str()));
    Setup {
        tests: has(&["test", "tests", "spec", "specs", "__tests__"]),
        ci: value["ci"].is_object() || has(&[".travis.yml", ".gitlab-ci.yml", ".circleci"]),
        container: has(&[
            "dockerfile",
            "docker-compose.yml",
            "docker-compose.yaml",
            "compose.yml",
            "compose.yaml",
        ]),
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn readme(value: &Value) -> &str {
    (0..5)
        .find_map(|i| value[format!("m{i}")]["text"].as_str())
        .unwrap_or("")
}

fn name(value: &Value) -> Option<Name> {
    let (owner, repo) = value.as_str()?.split_once('/')?;
    Name::new(owner, repo)
}

fn names(nodes: &Value) -> Vec<Name> {
    list(nodes)
        .iter()
        .filter_map(|node| name(&node["nameWithOwner"]))
        .collect()
}

fn commits(value: &Value) -> Vec<Commit> {
    let read = |node: &Value| {
        let author = &node["author"];
        let is_bot = [&author["name"], &author["user"]["login"]]
            .iter()
            .filter_map(|name| name.as_str())
            .any(is_bot);
        Some(Commit {
            sha: node["oid"].as_str()?.into(),
            day: day_of(node["committedDate"].as_str()?)?,
            title: node["messageHeadline"].as_str().unwrap_or("").into(),
            is_bot,
        })
    };
    list(&value["defaultBranchRef"]["target"]["history"]["nodes"])
        .iter()
        .filter_map(read)
        .collect()
}

fn is_bot(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let known = [
        "dependabot",
        "renovate",
        "greenkeeper",
        "github-actions",
        "github actions",
        "pre-commit-ci",
        "snyk-bot",
        "allcontributors",
    ];
    name.ends_with("[bot]") || known.iter().any(|bot| name.starts_with(bot))
}

#[derive(Default)]
struct Candidates {
    /// The promising ones first.
    all: Vec<Name>,
    /// Those that GitHub lists as the project's forks.
    forks: Vec<Name>,
}

/// Forks, repositories with the same name, and links in issues about the
/// project's future.
fn find_candidates(graph: &dyn Graph, item: &mut Evidence, since: &str) -> Candidates {
    let project = &item.project;
    let Some(name) = &project.name else {
        return Candidates::default();
    };
    let last = project.last_by_person().map_or(since, |c| c.day.as_str());
    let forks = repository(
        "project",
        name,
        "stars: forks(first: 15, orderBy: { field: STARGAZERS, direction: DESC }) {
           nodes { nameWithOwner }
         }
         recent: forks(first: 15, orderBy: { field: PUSHED_AT, direction: DESC }) {
           nodes { nameWithOwner }
         }",
    );
    let same_name = format!(
        "{} in:name is:public fork:true pushed:>={since} sort:stars",
        name.repo
    );
    let issues = format!(
        "repo:{name} is:issue in:title created:>{last} \
         maintained OR unmaintained OR abandoned OR successor OR revival"
    );
    let query = format!(
        "{{ {forks}
         same: search(type: REPOSITORY, first: 10, query: {}) {{
           nodes {{ ... on Repository {{ nameWithOwner }} }}
         }}
         issues: search(type: ISSUE, first: 8, query: {}) {{
           nodes {{ ... on Issue {{ number title createdAt body }} }}
         }} }}",
        quoted(&same_name),
        quoted(&issues)
    );
    let answer = match graph.ask(&query) {
        Ok(answer) => answer,
        Err(e) => {
            item.problem = Some(e);
            return Candidates::default();
        }
    };
    if answer.problem.is_some() {
        item.problem.clone_from(&answer.problem);
    }
    let forks = &answer.data["project"];
    let mut candidates = names(&forks["stars"]["nodes"]);
    let recent = names(&forks["recent"]["nodes"]);
    let forks = candidates.iter().chain(&recent).cloned().collect();
    for issue in list(&answer.data["issues"]["nodes"]) {
        let day = issue["createdAt"].as_str().and_then(day_of);
        let (Some(number), Some(day)) = (issue["number"].as_u64(), day) else {
            continue;
        };
        let title = issue["title"].as_str().unwrap_or("").to_string();
        item.questions.push(Question { number, title, day });
        // A pasted log can hold many links.
        let links = links(issue["body"].as_str().unwrap_or(""));
        candidates.extend(links.into_iter().take(3));
    }
    candidates.extend(names(&answer.data["same"]["nodes"]));
    candidates.extend(recent);
    Candidates {
        all: candidates,
        forks,
    }
}

/// Adds the candidates that have a tie to the project. Returns the forks among
/// them with their default branches.
fn find_ties(
    graph: &dyn Graph,
    item: &mut Evidence,
    batch: &[Name],
    known_forks: &[Name],
    since: &str,
) -> Vec<(Name, String)> {
    let mut forks = Vec::new();
    let project = &item.project;
    let Some(own) = project.name.clone() else {
        return forks;
    };
    // The newest commits may be a goodbye that the successor never took over,
    // so ask for older ones too.
    let last = project.commits.len().saturating_sub(1);
    let probes: String = [0, last / 4, last]
        .iter()
        .filter_map(|&i| project.commits.get(i))
        .enumerate()
        .map(|(n, commit)| format!("h{n}: object(oid: {}) {{ oid }} ", quoted(&commit.sha)))
        .collect();
    let fields = format!(
        "nameWithOwner isPrivate isFork parent {{ nameWithOwner }} stargazerCount isArchived
         {} {probes}",
        history(20)
    );
    let parts: String = batch
        .iter()
        .enumerate()
        .map(|(i, name)| {
            // A fork's README is a copy, and proves nothing.
            let readme = if known_forks.contains(name) {
                ""
            } else {
                README
            };
            repository(&format!("c{i}"), name, &format!("{fields} {readme}"))
        })
        .collect();
    let answer = match graph.ask(&format!("{{ {parts} }}")) {
        Ok(answer) => answer,
        Err(e) => {
            item.problem = Some(e);
            return forks;
        }
    };
    let pointed: Vec<Name> = project
        .notice
        .iter()
        .flat_map(|n| n.moved_to.clone())
        .collect();
    let original = project.parent.clone();
    if answer.problem.is_some() {
        item.problem.clone_from(&answer.problem);
    }
    for (i, asked) in batch.iter().enumerate() {
        let value = &answer.data[format!("c{i}")];
        // A renamed repository answers with its new name.
        let Some(name) = name(&value["nameWithOwner"]) else {
            continue;
        };
        // A login can see private ones, and reports get pasted in public.
        if value["isPrivate"] == true {
            continue;
        }
        if name == own || item.relatives.iter().any(|r| r.name == name) {
            continue;
        }
        let is_fork = value["isFork"].as_bool().unwrap_or(false);
        let parent = self::name(&value["parent"]["nameWithOwner"]);
        let has_our_commits = (0..3).any(|n| value[format!("h{n}")]["oid"].is_string());
        let tie = if pointed.contains(asked) {
            Tie::ReadmePoints
        } else if original.as_ref() == Some(asked) {
            Tie::Original
        } else if is_fork && parent.as_ref() == Some(&own) {
            Tie::Fork { ahead: None }
        } else if has_our_commits && !is_fork {
            // Forks share one store of commits, so for them this proves nothing.
            Tie::SameHistory
        } else if !is_fork && names_project(readme(value), &own) {
            Tie::NamesIt
        } else {
            continue;
        };
        let day = commits(value)
            .into_iter()
            .find(|c| !c.is_bot)
            .map(|c| c.day);
        // Only active ones matter, and most forks never were.
        if day.as_deref().is_none_or(|day| day < since) {
            continue;
        }
        if tie == (Tie::Fork { ahead: None })
            && let Some(branch) = value["defaultBranchRef"]["name"].as_str()
        {
            forks.push((name.clone(), branch.to_string()));
        }
        item.relatives.push(Relative {
            name,
            stars: value["stargazerCount"].as_u64().unwrap_or(0),
            is_archived: value["isArchived"].as_bool().unwrap_or(false),
            day,
            tie,
        });
    }
    forks
}

/// `OWNER/NAME` in the text, not as a part of a longer name.
fn names_project(text: &str, own: &Name) -> bool {
    let text = text.to_ascii_lowercase();
    let own = own.to_string().to_ascii_lowercase();
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    text.match_indices(&own).any(|(at, _)| {
        !text[..at].ends_with(is_part) && !text[at + own.len()..].starts_with(is_part)
    })
}

fn count_ahead(graph: &dyn Graph, item: &mut Evidence, forks: &[(Name, String)]) {
    let Some(own) = item.project.name.clone().filter(|_| !forks.is_empty()) else {
        return;
    };
    let compare: String = forks
        .iter()
        .enumerate()
        .map(|(i, (fork, branch))| {
            let head = quoted(&format!("{}:{branch}", fork.owner));
            format!("a{i}: compare(headRef: {head}) {{ aheadBy }} ")
        })
        .collect();
    let fields = format!("defaultBranchRef {{ {compare} }}");
    let answer = match graph.ask(&format!("{{ {} }}", repository("p", &own, &fields))) {
        Ok(answer) => answer,
        Err(e) => {
            item.problem = Some(e);
            return;
        }
    };
    // A fork that cannot be compared stays, without a number.
    for (i, (fork, _)) in forks.iter().enumerate() {
        let ahead = answer.data["p"]["defaultBranchRef"][format!("a{i}")]["aheadBy"].as_u64();
        if let Some(relative) = item.relatives.iter_mut().find(|r| r.name == *fork) {
            relative.tie = Tie::Fork { ahead };
        }
    }
    item.relatives
        .retain(|r| r.tie != Tie::Fork { ahead: Some(0) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_text_cannot_add_qualifiers() {
        let filter = Filter {
            words: Some("x\" user:evil".into()),
            language: Some("c++\" user:evil".into()),
            min_stars: 5,
            day: "2022-01-01".into(),
            ..Filter::default()
        };
        assert_eq!(
            filter.query(),
            "x  user evil in:name,description,readme stars:>=5 pushed:<2022-01-01 \
             is:public archived:false sort:stars language:\"c++ user:evil\""
        );
        assert_eq!(quoted("a\"b\\\n"), r#""a\"b\\\n""#);
    }

    #[test]
    fn active_and_archived_searches() {
        let filter = Filter {
            is_active: true,
            is_archived: true,
            day: "2025-12-22".into(),
            ..Filter::default()
        };
        assert_eq!(
            filter.query(),
            "stars:>=0 pushed:>=2025-12-22 is:public archived:true sort:stars"
        );
    }

    #[test]
    fn counts_people_in_the_last_year() {
        let node = |day: &str, kind: &str, login: &str| {
            serde_json::json!({ "createdAt": format!("{day}T00:00:00Z"),
                "author": { "__typename": kind, "login": login } })
        };
        let mut deleted = node("2026-01-01", "", "");
        deleted["author"] = Value::Null;
        let value = serde_json::json!({ "nodes": [
            node("2026-03-01", "User", "ann"),
            node("2026-02-01", "Bot", "x"),
            node("2026-02-01", "User", "dependabot-preview"),
            deleted,
            node("2024-01-01", "User", "ann"),
        ] });
        let two = Tally {
            count: 2,
            is_more: false,
        };
        assert_eq!(tally(&value, "2025-12-22"), two);
        let full = serde_json::json!({ "nodes": vec![node("2026-03-01", "User", "ann"); NEWEST] });
        assert!(tally(&full, "2025-12-22").is_more);
        assert_eq!(tally(&Value::Null, "2025-12-22"), Tally::default());
    }

    #[test]
    fn only_web_addresses() {
        let read = |text: &str| web_address(text.into());
        assert_eq!(read("example.org").as_deref(), Some("https://example.org"));
        assert_eq!(read(" http://a.b/c ").as_deref(), Some("http://a.b/c"));
        for bad in [
            "",
            "javascript:alert(1)",
            "file:///etc",
            "soon",
            "me@a.b",
            "a b.c",
            "https://",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn keeps_the_order() {
        let work: Vec<u32> = (0..100).collect();
        assert_eq!(
            at_once(&work, |n| n * 2),
            (0..200).step_by(2).collect::<Vec<_>>()
        );
        assert!(at_once(&[], |n: &u32| *n).is_empty());
    }

    #[test]
    fn bots() {
        for name in [
            "dependabot[bot]",
            "x[bot]",
            "renovate-bot",
            "GitHub Actions",
        ] {
            assert!(is_bot(name), "{name}");
        }
        for name in ["Abbot", "Robot Person", "bot-lover"] {
            assert!(!is_bot(name), "{name}");
        }
    }

    #[test]
    fn whole_names_only() {
        let own = Name::parse("me/tool").unwrap();
        assert!(names_project("From https://github.com/Me/Tool.", &own));
        assert!(!names_project("me/tool-two, me/toolbox, acme/tool", &own));
    }
}
