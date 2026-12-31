//! Gathers the evidence: first the projects, then names of possible
//! relatives, then what ties each of them to the project.

use crate::date::day_of;
use crate::github::Graph;
use crate::kinds::{Kind, is_about, is_reading, mix};
use crate::manifest;
use crate::name::{Name, links};
use crate::notice;
use crate::registry::{Package, Registry};
use crate::verdict::{
    Ask, Commit, Demand, Evidence, Project, Question, Relative, Setup, Tally, Tie, Wish,
};
use serde_json::Value;
use std::fmt::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const COMMITS: usize = 50;
// GitHub gives up on a query after about ten seconds.
pub const PROJECTS_PER_QUERY: usize = 3;
const TOPICS_PER_QUERY: usize = 6;
/// How many of the newest issues, pull requests and forks to read.
const NEWEST: usize = 50;
const WORKERS: usize = 8;
const RELATIVES_PER_QUERY: usize = 15;
const MAX_RELATIVES: usize = 50;

pub(crate) const README: &str = r#"
  m0: object(expression: "HEAD:README.md") { ... on Blob { text } }
  m1: object(expression: "HEAD:readme.md") { ... on Blob { text } }
  m2: object(expression: "HEAD:README.rst") { ... on Blob { text } }
  m3: object(expression: "HEAD:README") { ... on Blob { text } }
  m4: object(expression: "HEAD:Readme.md") { ... on Blob { text } }"#;

/// A GraphQL string. JSON's escapes are valid there too.
pub(crate) fn quoted(text: &str) -> String {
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
    /// Not in the README, where many projects name many things.
    pub skips_readme: bool,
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
    /// GitHub's own search language, used instead of all the rest.
    pub raw: Option<String>,
}

impl Filter {
    pub fn query(&self) -> String {
        if let Some(raw) = &self.raw {
            // Never private ones: reports get pasted in public.
            return format!("{raw} is:public");
        }
        let mut query = String::new();
        if let Some(words) = &self.words {
            // Without `:` and quotes, words cannot become qualifiers.
            let words = words.replace([':', '"', '\\'], " ");
            let readme = if self.skips_readme { "" } else { ",readme" };
            let _ = write!(query, "{} in:name,description{readme} ", words.trim());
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

/// What a search by words brought back.
#[derive(Debug, Default)]
pub struct Found {
    pub names: Vec<Name>,
    /// How many match in all.
    pub total: u64,
    /// Lists of links, courses and the like that were left out.
    pub left_out: usize,
}

/// The matching repositories. Those that say the words about themselves come
/// before those that only mention them somewhere in a README.
pub fn search(graph: &dyn Graph, filter: &Filter, limit: usize) -> Result<Found, String> {
    let query = format!(
        "{{ search(type: REPOSITORY, first: 100, query: {}) {{
           repositoryCount nodes {{ ... on Repository {{ nameWithOwner description
             repositoryTopics(first: 20) {{ nodes {{ topic {{ name }} }} }} }} }}
         }} }}",
        quoted(&filter.query())
    );
    let answer = graph.ask(&query)?;
    if let Some(problem) = answer.problem {
        return Err(format!("the search failed: {problem}"));
    }
    let nodes = &answer.data["search"];
    let mut found = Found {
        total: nodes["repositoryCount"].as_u64().unwrap_or(0),
        ..Found::default()
    };
    let words = filter.words.as_deref().unwrap_or("");
    let mut only_mentioned = Vec::new();
    for node in list(&nodes["nodes"]) {
        let Some(name) = name(&node["nameWithOwner"]) else {
            continue;
        };
        let about = node["description"].as_str().unwrap_or("");
        let topics = topics_of(node);
        // Whoever writes the query themselves gets all of it.
        if filter.raw.is_none() && is_reading(&name.repo, about, &topics) {
            found.left_out += 1;
        } else if filter.raw.is_some() || is_about(words, &name.to_string(), about, &topics) {
            found.names.push(name);
        } else {
            only_mentioned.push(name);
        }
    }
    found.names.extend(only_mentioned);
    found.names.truncate(limit);
    Ok(found)
}

/// What a search over several kinds brought back.
#[derive(Debug, Default)]
pub struct Mixed {
    /// Each with the topic or the words it was found by.
    pub found: Vec<(Name, String)>,
    /// Lists of links, courses and the like that were left out.
    pub left_out: usize,
}

/// One search of a kind.
#[derive(Clone, Copy)]
enum By {
    Topic(&'static str),
    Words(&'static str),
}

/// The same search for every topic and all words of the kinds, mixed so that each kind and
/// each search gets its turn. Without `min_stars`, each kind has its own.
pub fn search_kinds(
    graph: &dyn Graph,
    kinds: &[&'static Kind],
    filter: &Filter,
    min_stars: Option<u64>,
    wanted: usize,
) -> Result<Mixed, String> {
    let searches: Vec<(By, u64)> = kinds
        .iter()
        .flat_map(|kind| {
            let topics = kind.topics.iter().map(|topic| By::Topic(topic));
            let all = topics.chain(kind.words.iter().map(|words| By::Words(words)));
            all.map(|by| (by, min_stars.unwrap_or(kind.min_stars)))
        })
        .collect();
    // Some are left out or found twice, and small topics run dry.
    let each = (wanted / searches.len().max(1) * 3 + 12).min(50);
    let batches: Vec<&[(By, u64)]> = searches.chunks(TOPICS_PER_QUERY).collect();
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
        .map(|kind| {
            let count = kind.topics.len() + kind.words.len();
            mix(lists.by_ref().take(count).collect())
        })
        .collect();
    let mut found: Vec<Tagged> = mix(by_kind);
    found.truncate(wanted);
    Ok(Mixed {
        found: found
            .into_iter()
            .map(|found| match found.by {
                By::Topic(topic) => (found.name, topic.to_string()),
                By::Words(words) => (found.name, format!("\"{words}\"")),
            })
            .collect(),
        left_out: mix(vec![left_out]).len(),
    })
}

/// Two are the same when the name is, whatever search they came from.
struct Tagged {
    name: Name,
    by: By,
}

impl PartialEq for Tagged {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// One search's results: the software, and what is only for reading.
#[derive(Default)]
struct Topic {
    software: Vec<Tagged>,
    reading: Vec<Name>,
}

fn search_topics(
    graph: &dyn Graph,
    searches: &[(By, u64)],
    filter: &Filter,
    each: usize,
) -> Result<Vec<Topic>, String> {
    let parts: String = searches
        .iter()
        .enumerate()
        .map(|(i, (by, min_stars))| {
            let mut filter = Filter {
                min_stars: *min_stars,
                ..filter.clone()
            };
            match by {
                By::Topic(topic) => filter.topic = Some((*topic).into()),
                By::Words(words) => {
                    filter.words = Some((*words).into());
                    filter.skips_readme = true;
                }
            }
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
    let read = |(i, (by, _)): (usize, &(By, u64))| {
        let mut found = Topic::default();
        for node in list(&answer.data[format!("t{i}")]["nodes"]) {
            let Some(name) = name(&node["nameWithOwner"]) else {
                continue;
            };
            let description = node["description"].as_str().unwrap_or("");
            let topics = topics_of(node);
            if let By::Words(words) = by
                && !is_about(words, &name.to_string(), description, &topics)
            {
                continue;
            }
            // Without any code there is no language.
            if node["primaryLanguage"]["name"].is_null()
                || is_reading(&name.repo, description, &topics)
            {
                found.reading.push(name);
            } else {
                found.software.push(Tagged { name, by: *by });
            }
        }
        found
    };
    Ok(searches.iter().enumerate().map(read).collect())
}

pub use wanted::{Asking, confirm, search_asking};

/// Runs the work on a few threads and keeps the order.
pub fn at_once<T: Sync, R: Send>(work: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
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
        find_branch(graph, &mut item, since);
        find_relatives(graph, &mut item, since);
        Some(item)
    }))
}

/// Some projects work on a branch of their own and leave the default one alone
/// between releases. They only look quiet.
fn find_branch(graph: &dyn Graph, item: &mut Evidence, since: &str) {
    let project = &item.project;
    let was_pushed = project.pushed.as_deref().is_some_and(|day| day >= since);
    if !was_pushed || project.is_archived || project.is_lively(since) {
        return;
    }
    let Some(name) = project.name.clone() else {
        return;
    };
    let fields = format!(
        "defaultBranchRef {{ name }}
         refs(refPrefix: \"refs/heads/\", first: 100) {{ nodes {{ name target {{ ... on Commit {{
           history(first: 10, since: \"{since}T00:00:00Z\") {{ totalCount nodes {{
             oid committedDate messageHeadline author {{ name user {{ login }} }}
           }} }} }} }} }} }}"
    );
    let answer = match graph.ask(&format!("{{ {} }}", repository("b", &name, &fields))) {
        Ok(answer) => answer,
        Err(e) => {
            item.problem = Some(e);
            return;
        }
    };
    let own = &answer.data["b"]["defaultBranchRef"]["name"];
    // The one with the most work. A website is not work on the project.
    let busiest = list(&answer.data["b"]["refs"]["nodes"])
        .iter()
        .filter(|branch| branch["name"] != *own && branch["name"] != "gh-pages")
        .filter_map(|branch| {
            let history = &branch["target"]["history"];
            let commits = read_commits(history);
            let has_people = commits.iter().any(|commit| !commit.is_bot);
            let work = history["totalCount"].as_u64()?;
            has_people.then_some((work, branch["name"].as_str()?, commits))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((_, branch, mut commits)) = busiest else {
        // It may only have been the part that could not be read.
        item.problem = item.problem.take().or(answer.problem);
        return;
    };
    let place = format!(
        "ref(qualifiedName: {})",
        quoted(&format!("refs/heads/{branch}"))
    );
    let years = commits_by_year(graph, &[name], since, &place).pop();
    let project = &mut item.project;
    if let Some(years) = years.filter(|years| !years.is_empty()) {
        project.years = years;
    }
    project.branch = Some(branch.to_string());
    project
        .commits
        .retain(|known| commits.iter().all(|new| new.sha != known.sha));
    commits.append(&mut project.commits);
    project.commits = commits;
}

fn find_relatives(graph: &dyn Graph, item: &mut Evidence, since: &str) {
    let project = &item.project;
    let pointed = project.notice.iter().flat_map(|n| n.moved_to.clone());
    let mut candidates: Vec<Name> = pointed.chain(project.parent.clone()).collect();
    let mut known_forks = Vec::new();
    let is_quiet = !project.is_lively(since);
    if (is_quiet || project.ask.is_some()) && !project.commits.is_empty() {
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
        "nameWithOwner description stargazerCount isArchived diskUsage createdAt pushedAt
         mentionableUsers {{ totalCount }}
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
         {} {README} {}",
        history(COMMITS),
        package_files()
    );
    let parts: String = batch
        .iter()
        .enumerate()
        .map(|(i, name)| repository(&format!("p{i}"), name, &fields))
        .collect();
    // At the same time, so that it costs no waiting.
    let (answer, mut years) = std::thread::scope(|scope| {
        let years = scope.spawn(|| commits_by_year(graph, batch, since, "defaultBranchRef"));
        let answer = graph.ask(&format!("{{ {parts} }}"));
        (answer, years.join().unwrap_or_default())
    });
    let answer = answer?;
    years.resize(batch.len(), Vec::new());
    let read = |(i, asked): (usize, &Name)| {
        let value = &answer.data[format!("p{i}")];
        if value.is_null() && answer.problem.is_none() {
            return None;
        }
        let mut project = project(value, since);
        project.name.get_or_insert_with(|| asked.clone());
        project.years.clone_from(&years[i]);
        Some(Evidence {
            project,
            problem: answer.problem.clone(),
            ..Evidence::default()
        })
    };
    Ok(batch.iter().enumerate().map(read).collect())
}

/// GitHub itself began in 2008; older history came with an import.
const FIRST_YEAR: u32 = 2008;

/// How many commits each year brought, from the first year with any until this
/// one. Nice to have, so what fails is left empty.
fn commits_by_year(
    graph: &dyn Graph,
    batch: &[Name],
    since: &str,
    place: &str,
) -> Vec<Vec<(u32, u64)>> {
    let last = since[..4].parse().unwrap_or(FIRST_YEAR) + 1;
    let years: String = (FIRST_YEAR..=last)
        .map(|year| {
            format!(
                "y{year}: history(since: \"{year}-01-01T00:00:00Z\", \
                 until: \"{year}-12-31T23:59:59Z\") {{ totalCount }} "
            )
        })
        .collect();
    let fields = format!("place: {place} {{ target {{ ... on Commit {{ {years} }} }} }}");
    let parts: String = batch
        .iter()
        .enumerate()
        .map(|(i, name)| repository(&format!("w{i}"), name, &fields))
        .collect();
    let Ok(answer) = graph.ask(&format!("{{ {parts} }}")) else {
        return Vec::new();
    };
    let read = |i: usize| {
        let target = &answer.data[format!("w{i}")]["place"]["target"];
        let counts: Option<Vec<(u32, u64)>> = (FIRST_YEAR..=last)
            .map(|year| Some((year, target[format!("y{year}")]["totalCount"].as_u64()?)))
            .collect();
        // A gap would look like a quiet year.
        let counts = counts.unwrap_or_default();
        counts.into_iter().skip_while(|(_, n)| *n == 0).collect()
    };
    (0..batch.len()).map(read).collect()
}

fn package_files() -> String {
    let read = |(i, file): (usize, &&str)| {
        format!("k{i}: object(expression: \"HEAD:{file}\") {{ ... on Blob {{ text }} }} ")
    };
    manifest::OWN.iter().enumerate().map(read).collect()
}

fn packages(value: &Value) -> Vec<Package> {
    let files = manifest::OWN.iter().enumerate();
    let mut found: Vec<Package> = files
        .filter_map(|(i, file)| {
            manifest::own_packages(file, value[format!("k{i}")]["text"].as_str()?)
        })
        .collect();
    let gem = list(&value["files"]["entries"])
        .iter()
        .filter_map(|entry| entry["name"].as_str()?.strip_suffix(".gemspec"))
        .find_map(|name| Package::new(Registry::RubyGems, name));
    found.extend(gem);
    found.dedup();
    found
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
    let description = text(&value["description"]).unwrap_or_default();
    let ask = notice::find_ask(&description).or_else(|| notice::find_ask(readme(value)));
    Project {
        ask: ask.map(|quote| Ask { quote, issue: None }),
        created: value["createdAt"].as_str().and_then(day_of),
        people: value["mentionableUsers"]["totalCount"]
            .as_u64()
            .unwrap_or(0),
        packages: packages(value),
        notice: name
            .as_ref()
            .and_then(|name| notice::find(readme(value), name)),
        name,
        opening: if description.trim().is_empty() {
            notice::opening(readme(value))
        } else {
            None
        },
        description,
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
        pushed: value["pushedAt"].as_str().and_then(day_of),
        branch: None,
        // Asked for separately.
        years: Vec::new(),
        has_more_commits: history["pageInfo"]["hasNextPage"]
            .as_bool()
            .unwrap_or(false),
        release: release["publishedAt"]
            .as_str()
            .and_then(day_of)
            .map(|day| (day, text(&release["tagName"]).unwrap_or_default())),
    }
}

pub(crate) fn topics_of(value: &Value) -> Vec<String> {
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

pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn readme(value: &Value) -> &str {
    (0..5)
        .find_map(|i| value[format!("m{i}")]["text"].as_str())
        .unwrap_or("")
}

pub(crate) fn name(value: &Value) -> Option<Name> {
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
    read_commits(&value["defaultBranchRef"]["target"]["history"])
}

fn read_commits(history: &Value) -> Vec<Commit> {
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
    list(&history["nodes"]).iter().filter_map(read).collect()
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
         maintained OR unmaintained OR abandoned OR successor OR revival OR maintainer"
    );
    let wishes = format!("repo:{name} is:issue is:open sort:reactions-+1-desc");
    let query = format!(
        "{{ {forks}
         same: search(type: REPOSITORY, first: 10, query: {}) {{
           nodes {{ ... on Repository {{ nameWithOwner }} }}
         }}
         issues: search(type: ISSUE, first: 8, query: {}) {{
           nodes {{ ... on Issue {{ number title createdAt body state authorAssociation }} }}
         }}
         wishes: search(type: ISSUE, first: 5, query: {}) {{
           nodes {{ ... on Issue {{ number title reactions(content: THUMBS_UP) {{ totalCount }} }} }}
         }}
         owner: repositoryOwner(login: {}) {{
           repositories(first: 3, privacy: PUBLIC, isFork: false, ownerAffiliations: OWNER,
             orderBy: {{ field: PUSHED_AT, direction: DESC }}) {{ nodes {{ nameWithOwner pushedAt }} }}
         }} }}",
        quoted(&same_name),
        quoted(&issues),
        quoted(&wishes),
        quoted(&name.owner)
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
        if is_open_ask(issue, &title) {
            // An issue has a day and a place to answer; a README has neither.
            let newer = |ask: &Ask| ask.issue.as_ref().is_none_or(|(old, _)| *old < day);
            if item.project.ask.as_ref().is_none_or(newer) {
                item.project.ask = Some(Ask {
                    quote: title.clone(),
                    issue: Some((day.clone(), number)),
                });
            }
        }
        item.questions.push(Question { number, title, day });
        // A pasted log can hold many links.
        let links = links(issue["body"].as_str().unwrap_or(""));
        candidates.extend(links.into_iter().take(3));
    }
    let voted = |wish: &Value| {
        Some(Wish {
            number: wish["number"].as_u64()?,
            title: wish["title"].as_str()?.into(),
            votes: wish["reactions"]["totalCount"]
                .as_u64()
                .filter(|votes| *votes >= 2)?,
        })
    };
    let wishes = list(&answer.data["wishes"]["nodes"]);
    item.wishes = wishes.iter().filter_map(voted).collect();
    let elsewhere = list(&answer.data["owner"]["repositories"]["nodes"]).iter();
    item.owner_seen = elsewhere
        .filter_map(|repo| {
            let other = self::name(&repo["nameWithOwner"])?;
            Some((other, day_of(repo["pushedAt"].as_str()?)?))
        })
        .find(|(other, _)| Some(other) != item.project.name.as_ref());
    candidates.extend(names(&answer.data["same"]["nodes"]));
    candidates.extend(recent);
    Candidates {
        all: candidates,
        forks,
    }
}

/// The newest open issue of each project in which its owner asks for a
/// maintainer, in the order of `names`.
pub fn asks_in_issues(graph: &dyn Graph, names: &[Name]) -> Result<Vec<Option<Ask>>, String> {
    let batches: Vec<&[Name]> = names.chunks(ISSUE_SEARCHES).collect();
    let answers = at_once(&batches, |batch| {
        let parts: String = batch
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let query = format!(
                    "repo:{name} is:issue is:open in:title sort:created-desc \
                     maintainer OR maintainers OR adoption"
                );
                format!(
                    "a{i}: search(type: ISSUE, first: 20, query: {}) {{
                       nodes {{ ... on Issue {{ number title createdAt state authorAssociation }} }}
                     }}\n",
                    quoted(&query)
                )
            })
            .collect();
        let answer = graph.ask(&format!("{{ {parts} }}"))?;
        if let Some(problem) = answer.problem {
            return Err(format!(
                "the search for the owner's request failed: {problem}"
            ));
        }
        let newest = |i: usize| {
            list(&answer.data[format!("a{i}")]["nodes"])
                .iter()
                .filter_map(|issue| {
                    let title = issue["title"].as_str()?;
                    let day = day_of(issue["createdAt"].as_str()?)?;
                    let number = issue["number"].as_u64()?;
                    is_open_ask(issue, title).then(|| Ask {
                        quote: title.into(),
                        issue: Some((day, number)),
                    })
                })
                .max_by(|a, b| a.issue.cmp(&b.issue))
        };
        Ok((0..batch.len()).map(newest).collect::<Vec<_>>())
    });
    let answers: Result<Vec<_>, String> = answers.into_iter().collect();
    Ok(answers?.into_iter().flatten().collect())
}

/// Searches in one question to GitHub.
const ISSUE_SEARCHES: usize = 10;

/// An open issue in which someone who runs the project asks for a maintainer.
fn is_open_ask(issue: &Value, title: &str) -> bool {
    let association = issue["authorAssociation"].as_str().unwrap_or("");
    matches!(association, "OWNER" | "MEMBER" | "COLLABORATOR")
        && issue["state"] == "OPEN"
        && notice::asks(title)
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

mod wanted {
    use super::*;
    use std::cmp::Reverse;

    const READMES_PER_QUERY: usize = 12;

    /// How owners put it. GitHub's search ignores endings, so these also find
    /// "maintainers".
    const PHRASES: [&str; 11] = [
        "looking for maintainer",
        "looking for a maintainer",
        "looking for new maintainer",
        "looking for a new maintainer",
        "looking for co-maintainer",
        "maintainer wanted",
        "maintainer needed",
        "seeking maintainer",
        "seeking a maintainer",
        "needs a maintainer",
        "up for adoption",
    ];

    /// A project that seems to ask for a maintainer.
    #[derive(Clone, Debug)]
    pub struct Asking {
        pub name: Name,
        pub stars: u64,
        /// The owner's open issue; without one it is in the README or the
        /// description, and has to be read to be sure.
        pub ask: Option<Ask>,
    }

    /// Reads the README and description, and says for each whether it asks. The
    /// search also finds texts where the words mean something else.
    pub fn confirm(graph: &dyn Graph, names: &[Name]) -> Result<Vec<bool>, String> {
        let batches: Vec<&[Name]> = names.chunks(READMES_PER_QUERY).collect();
        let answers = at_once(&batches, |batch| {
            let parts = batch.iter().enumerate().map(|(i, name)| {
                format!(
                    "t{i}: repository(owner: {}, name: {}) {{ description {README} }} ",
                    quoted(&name.owner),
                    quoted(&name.repo)
                )
            });
            let answer = graph.ask(&format!("{{ {} }}", parts.collect::<String>()))?;
            if let Some(problem) = answer.problem {
                return Err(format!("the READMEs could not be read: {problem}"));
            }
            let asks = (0..batch.len()).map(|i| {
                let project = &answer.data[format!("t{i}")];
                let description = project["description"].as_str().unwrap_or("");
                notice::find_ask(description).is_some()
                    || notice::find_ask(readme(project)).is_some()
            });
            Ok(asks.collect::<Vec<bool>>())
        });
        let answers: Result<Vec<Vec<bool>>, String> = answers.into_iter().collect();
        Ok(answers?.concat())
    }

    /// Projects whose owner asks for a maintainer: in an open issue since
    /// `day`, or in the README or description. Most stars first; with `newest`,
    /// the newest issue first, and those without one last.
    pub fn search_asking(
        graph: &dyn Graph,
        filter: &Filter,
        newest: bool,
    ) -> Result<Vec<Asking>, String> {
        let language = filter
            .language
            .as_ref()
            .map(|name| format!(" language:\"{}\"", name.replace(['"', '\\'], "")));
        let language = language.unwrap_or_default();
        // Apart, because GitHub answers two small questions sooner than a big one.
        let work: Vec<(&str, bool)> = PHRASES
            .iter()
            .flat_map(|phrase| [(*phrase, true), (*phrase, false)])
            .collect();
        let answers = at_once(&work, |(phrase, in_issues)| {
            graph.ask(&if *in_issues {
                let query = format!(
                    "\"{phrase}\" in:title is:issue is:open is:public archived:false \
                     created:>={}{language}",
                    filter.day
                );
                format!(
                    "{{ issues: search(type: ISSUE, first: 100, query: {}) {{
                       nodes {{ ... on Issue {{ number title createdAt state authorAssociation
                         repository {{ nameWithOwner stargazerCount isPrivate }} }} }}
                     }} }}",
                    quoted(&query)
                )
            } else {
                let query = format!(
                    "\"{phrase}\" in:description,readme stars:>={} is:public archived:false \
                     sort:stars{language}",
                    filter.min_stars
                );
                format!(
                    "{{ projects: search(type: REPOSITORY, first: 60, query: {}) {{
                       nodes {{ ... on Repository {{ nameWithOwner stargazerCount description
                         primaryLanguage {{ name }}
                         repositoryTopics(first: 20) {{ nodes {{ topic {{ name }} }} }} }} }}
                     }} }}",
                    quoted(&query)
                )
            })
        });
        let mut found: Vec<Asking> = Vec::new();
        let mut in_text: Vec<Asking> = Vec::new();
        for answer in answers {
            let answer = answer?;
            if let Some(problem) = answer.problem {
                return Err(format!("the search failed: {problem}"));
            }
            for issue in list(&answer.data["issues"]["nodes"]) {
                let title = issue["title"].as_str().unwrap_or("");
                let project = &issue["repository"];
                let stars = project["stargazerCount"].as_u64().unwrap_or(0);
                let (Some(name), Some(day), Some(number)) = (
                    name(&project["nameWithOwner"]),
                    issue["createdAt"].as_str().and_then(day_of),
                    issue["number"].as_u64(),
                ) else {
                    continue;
                };
                if stars < filter.min_stars
                    || project["isPrivate"] == true
                    || !is_open_ask(issue, title)
                {
                    continue;
                }
                let ask = Ask {
                    quote: title.into(),
                    issue: Some((day, number)),
                };
                match found.iter_mut().find(|asking| asking.name == name) {
                    None => found.push(Asking {
                        name,
                        stars,
                        ask: Some(ask),
                    }),
                    Some(known) if known.ask.as_ref().is_some_and(|old| old.issue < ask.issue) => {
                        known.ask = Some(ask);
                    }
                    Some(_) => {}
                }
            }
            for project in list(&answer.data["projects"]["nodes"]) {
                let Some(name) = name(&project["nameWithOwner"]) else {
                    continue;
                };
                let description = project["description"].as_str().unwrap_or("");
                if project["primaryLanguage"]["name"].is_null()
                    || is_reading(&name.repo, description, &topics_of(project))
                {
                    continue;
                }
                let stars = project["stargazerCount"].as_u64().unwrap_or(0);
                in_text.push(Asking {
                    name,
                    stars,
                    ask: None,
                });
            }
        }
        for asking in in_text {
            if !found.iter().any(|known| known.name == asking.name) {
                found.push(asking);
            }
        }
        found.sort_by_cached_key(|asking| {
            let issue = asking.ask.as_ref().and_then(|ask| ask.issue.clone());
            let day = issue.map(|(day, _)| day).filter(|_| newest);
            (newest && asking.ask.is_none(), Reverse((day, asking.stars)))
        });
        Ok(found)
    }
}

/// The public projects someone has starred, newest star first, as (name, day
/// of the last push, archived, stars). Without a login, those of the token's owner.
pub fn starred(graph: &dyn Graph, login: Option<&str>) -> Result<Vec<Starred>, String> {
    let who = login.map_or("viewer".into(), |login| {
        format!("user(login: {})", quoted(login))
    });
    let mut all = Vec::new();
    let mut after = Value::Null;
    loop {
        let query = format!(
            "{{ who: {who} {{ starredRepositories(first: 100, after: {after},
                 orderBy: {{ field: STARRED_AT, direction: DESC }}) {{
                 pageInfo {{ hasNextPage endCursor }}
                 nodes {{ nameWithOwner pushedAt isArchived isPrivate stargazerCount }}
               }} }} }}"
        );
        let answer = graph.ask(&query)?;
        if let Some(problem) = answer.problem {
            return Err(format!("the stars could not be read: {problem}"));
        }
        let page = &answer.data["who"]["starredRepositories"];
        if page.is_null() {
            return Err("GitHub has no such user".into());
        }
        for node in list(&page["nodes"]) {
            if let Some(name) = name(&node["nameWithOwner"])
                && node["isPrivate"] != true
            {
                all.push(Starred {
                    name,
                    pushed: node["pushedAt"]
                        .as_str()
                        .and_then(day_of)
                        .unwrap_or_default(),
                    is_archived: node["isArchived"] == true,
                    stars: node["stargazerCount"].as_u64().unwrap_or(0),
                });
            }
        }
        if page["pageInfo"]["hasNextPage"] != true || all.len() >= MAX_STARRED {
            return Ok(all);
        }
        after = page["pageInfo"]["endCursor"].clone();
    }
}

const MAX_STARRED: usize = 5000;

pub struct Starred {
    pub name: Name,
    pub pushed: String,
    pub is_archived: bool,
    pub stars: u64,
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
