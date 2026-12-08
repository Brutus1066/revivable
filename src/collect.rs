//! Gathers the evidence: first the projects, then names of possible
//! relatives, then what ties each of them to the project.

use crate::date::day_of;
use crate::github::Graph;
use crate::name::{Name, links};
use crate::notice;
use crate::verdict::{Commit, Evidence, Project, Question, Relative, Tie};
use serde_json::Value;
use std::fmt::Write;

const COMMITS: usize = 50;
const PROJECTS_PER_QUERY: usize = 10;
const WORKERS: usize = 6;
const RELATIVES_PER_QUERY: usize = 25;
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
    pub quiet_since: String,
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
            "stars:>={} pushed:<{} is:public archived:false sort:stars",
            self.min_stars, self.quiet_since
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

/// `None` for a repository that does not exist or is private.
pub fn assess(
    graph: &dyn Graph,
    wanted: &[Name],
    since: &str,
) -> Result<Vec<Option<Evidence>>, String> {
    let mut all = Vec::new();
    for batch in wanted.chunks(PROJECTS_PER_QUERY) {
        all.extend(projects(graph, batch)?);
    }
    let mut items: Vec<&mut Evidence> = all.iter_mut().flatten().collect();
    let per_worker = items.len().div_ceil(WORKERS).max(1);
    std::thread::scope(|scope| {
        for share in items.chunks_mut(per_worker) {
            scope.spawn(move || {
                for item in share {
                    find_relatives(graph, item, since);
                }
            });
        }
    });
    Ok(all)
}

fn find_relatives(graph: &dyn Graph, item: &mut Evidence, since: &str) {
    let project = &item.project;
    let pointed = project.notice.iter().flat_map(|n| n.moved_to.clone());
    let mut candidates: Vec<Name> = pointed.chain(project.parent.clone()).collect();
    if !project.is_lively(since) && !project.commits.is_empty() {
        candidates.extend(find_candidates(graph, item, since));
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
        forks.extend(find_ties(graph, item, batch, since));
    }
    count_ahead(graph, item, &forks);
}

fn projects(graph: &dyn Graph, batch: &[Name]) -> Result<Vec<Option<Evidence>>, String> {
    let fields = format!(
        "nameWithOwner description stargazerCount isArchived diskUsage
         parent {{ nameWithOwner }} primaryLanguage {{ name }} licenseInfo {{ spdxId }}
         issues(states: OPEN) {{ totalCount }}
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
        let mut project = project(value);
        project.name.get_or_insert_with(|| asked.clone());
        Some(Evidence {
            project,
            problem: answer.problem.clone(),
            ..Evidence::default()
        })
    };
    Ok(batch.iter().enumerate().map(read).collect())
}

fn project(value: &Value) -> Project {
    let text = |value: &Value| value.as_str().map(str::to_string);
    let name = name(&value["nameWithOwner"]);
    let release = &value["releases"]["nodes"][0];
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

/// Forks, repositories with the same name, and links in issues about the
/// project's future.
fn find_candidates(graph: &dyn Graph, item: &mut Evidence, since: &str) -> Vec<Name> {
    let project = &item.project;
    let Some(name) = &project.name else {
        return Vec::new();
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
            return Vec::new();
        }
    };
    if answer.problem.is_some() {
        item.problem.clone_from(&answer.problem);
    }
    let forks = &answer.data["project"];
    let mut candidates = names(&forks["stars"]["nodes"]);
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
    candidates.extend(names(&forks["recent"]["nodes"]));
    candidates
}

/// Adds the candidates that have a tie to the project. Returns the forks among
/// them with their default branches.
fn find_ties(
    graph: &dyn Graph,
    item: &mut Evidence,
    batch: &[Name],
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
         {} {probes} {README}",
        history(20)
    );
    let parts: String = batch
        .iter()
        .enumerate()
        .map(|(i, name)| repository(&format!("c{i}"), name, &fields))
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
            quiet_since: "2022-01-01".into(),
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
