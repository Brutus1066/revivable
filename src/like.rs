//! Projects like a given one, by what they say about themselves: shared
//! topics and words, where rare ones count for more. No model, so every
//! result can say why it is there.

use crate::collect::{at_once, list, name, quoted, readme, topics_of};
use crate::github::Graph;
use crate::kinds::{self, is_about, is_reading};
use crate::name::Name;
use crate::notice;
use serde_json::Value;

/// Which of them to look for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Pulse {
    #[default]
    Any,
    /// Something pushed in the last year.
    Active,
    /// Nothing pushed for three years.
    Quiet,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Like {
    pub name: Name,
    /// What both say, the rarest first.
    pub shares: Vec<String>,
}

const MOST_TOPICS: usize = 10;
const MOST_WORDS: usize = 10;
const EACH: usize = 40;
/// Searches in one question to GitHub.
const PER_QUERY: usize = 5;
/// Of what the project itself says, this much has to be shared.
const LEAST_SHARED: f64 = 0.25;

/// A topic or a word of the project, and how much sharing it means.
struct Trait {
    text: String,
    is_topic: bool,
    weight: f64,
}

/// The closest first. `qualifiers` narrow every search, in GitHub's own terms.
pub fn search(
    graph: &dyn Graph,
    asked: &Name,
    qualifiers: &str,
    wanted: usize,
) -> Result<Vec<Like>, String> {
    let fields = format!(
        "nameWithOwner description repositoryTopics(first: 20) {{ nodes {{ topic {{ name }} }} }} {}",
        crate::collect::README
    );
    let query = format!(
        "{{ like: repository(owner: {}, name: {}) {{ {fields} }} }}",
        quoted(&asked.owner),
        quoted(&asked.repo)
    );
    let answer = graph.ask(&query)?;
    let own = &answer.data["like"];
    // A renamed project answers under its new name.
    let Some(own_name) = name(&own["nameWithOwner"]) else {
        return Err(answer.problem.unwrap_or_else(|| {
            format!("GitHub has no public repository {asked}; check the spelling")
        }));
    };
    let mut about = own["description"].as_str().unwrap_or("").to_string();
    if about.trim().is_empty() {
        about = notice::opening(readme(own)).unwrap_or_default();
    }
    let mut topics = topics_of(own);
    topics.truncate(MOST_TOPICS);
    let mut words = words_of(&format!("{} {about}", own_name.repo));
    words.truncate(MOST_WORDS);

    let count = |query: String| format!("{} {qualifiers}", query.trim());
    let mut searches: Vec<(String, usize)> = topics
        .iter()
        .map(|topic| (count(format!("topic:{topic} sort:stars")), EACH))
        .collect();
    // Only how many there are: the rarer a word, the more it says.
    let is_in = "in:name,description is:public";
    searches.extend(words.iter().map(|word| (format!("{word} {is_in}"), 1)));
    let answers = ask(graph, &searches)?;
    let mut found: Vec<Value> = Vec::new();
    let mut traits: Vec<Trait> = Vec::new();
    let texts = topics.iter().chain(&words).enumerate();
    for ((i, text), answer) in texts.zip(answers) {
        let is_topic = i < topics.len();
        traits.push(Trait {
            text: text.clone(),
            is_topic,
            weight: weight(answer["repositoryCount"].as_u64().unwrap_or(0)),
        });
        if is_topic {
            found.extend(list(&answer["nodes"]).iter().cloned());
        }
    }

    let mut rare: Vec<&Trait> = traits.iter().filter(|t| !t.is_topic).collect();
    rare.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    let word = |i: usize| rare.get(i).map(|word| word.text.as_str());
    let mut texts: Vec<String> = [(0, 1), (0, 2), (1, 2), (0, 3)]
        .iter()
        .filter_map(|(a, b)| Some(format!("{} {}", word(*a)?, word(*b)?)))
        .collect();
    texts.extend(rare.first().map(|word| word.text.clone()));
    // Words that a kind knows to belong to the same corner of GitHub.
    let known = kinds::all().iter().flat_map(|kind| kind.words.iter());
    let known = known.filter(|words| is_about(words, &own_name.to_string(), &about, &topics));
    texts.extend(known.take(6).map(|words| words.to_string()));
    texts.dedup();
    let searches: Vec<(String, usize)> = texts
        .iter()
        .map(|text| (count(format!("{text} in:name,description")), EACH))
        .collect();
    for answer in ask(graph, &searches)? {
        found.extend(list(&answer["nodes"]).iter().cloned());
    }
    Ok(closest(&own_name, &traits, &found, wanted))
}

fn weight(count: u64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let count = count as f64;
    (5e7 / (count + 1.0)).ln().clamp(0.5, 14.0)
}

fn closest(own: &Name, traits: &[Trait], found: &[Value], wanted: usize) -> Vec<Like> {
    let most: f64 = traits.iter().map(|t| t.weight).sum();
    let mut all: Vec<(f64, u64, Like)> = Vec::new();
    for node in found {
        let Some(name) = name(&node["nameWithOwner"]) else {
            continue;
        };
        let about = node["description"].as_str().unwrap_or("");
        let topics = topics_of(node);
        if name == *own
            || all.iter().any(|(_, _, known)| known.name == name)
            || node["primaryLanguage"]["name"].is_null()
            || is_reading(&name.repo, about, &topics)
        {
            continue;
        }
        // Only the beginning: some pages are stuffed with words.
        let start: String = about.chars().take(300).collect();
        let words = words_of(&format!("{} {start} {}", name.repo, topics.join(" ")));
        let mut shared: Vec<&Trait> = traits
            .iter()
            .filter(|t| if t.is_topic { &topics } else { &words }.contains(&t.text))
            .collect();
        let score: f64 = shared.iter().map(|t| t.weight).sum();
        let is_enough = shared.len() > 1 || traits.len() < 3;
        if shared.is_empty() || !is_enough || score < most * LEAST_SHARED {
            continue;
        }
        shared.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        let mut shares: Vec<String> = Vec::new();
        for one in shared {
            // "torrent" says nothing next to "torrent-tracker".
            if shares.len() < 4 && !shares.iter().any(|known| known.contains(&one.text)) {
                shares.push(one.text.clone());
            }
        }
        let stars = node["stargazerCount"].as_u64().unwrap_or(0);
        all.push((score, stars, Like { name, shares }));
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
    all.into_iter()
        .take(wanted)
        .map(|(_, _, like)| like)
        .collect()
}

/// The answers in the order of the searches.
fn ask(graph: &dyn Graph, searches: &[(String, usize)]) -> Result<Vec<Value>, String> {
    let batches: Vec<&[(String, usize)]> = searches.chunks(PER_QUERY).collect();
    let answers = at_once(&batches, |batch| {
        let one = |(i, (query, first)): (usize, &(String, usize))| {
            format!(
                "l{i}: search(type: REPOSITORY, first: {first}, query: {}) {{ repositoryCount
                   nodes {{ ... on Repository {{ nameWithOwner description stargazerCount
                     primaryLanguage {{ name }}
                     repositoryTopics(first: 20) {{ nodes {{ topic {{ name }} }} }} }} }} }}\n",
                quoted(query)
            )
        };
        let parts: String = batch.iter().enumerate().map(one).collect();
        let mut answer = graph.ask(&format!("{{ {parts} }}"))?;
        if let Some(problem) = answer.problem {
            return Err(format!("the search failed: {problem}"));
        }
        let read = |i: usize| answer.data[format!("l{i}")].take();
        Ok((0..batch.len()).map(read).collect::<Vec<Value>>())
    });
    let answers: Result<Vec<Vec<Value>>, String> = answers.into_iter().collect();
    Ok(answers?.into_iter().flatten().collect())
}

/// Words that say what something is, each once, in lower case and singular.
fn words_of(text: &str) -> Vec<String> {
    // Common in descriptions of anything.
    const EMPTY: &[&str] = &[
        "about",
        "all",
        "also",
        "and",
        "any",
        "app",
        "application",
        "are",
        "available",
        "based",
        "been",
        "best",
        "better",
        "build",
        "built",
        "but",
        "can",
        "code",
        "com",
        "community",
        "completely",
        "create",
        "custom",
        "development",
        "easily",
        "easy",
        "fast",
        "feature",
        "for",
        "free",
        "fork",
        "from",
        "full",
        "fully",
        "geared",
        "get",
        "github",
        "good",
        "great",
        "has",
        "have",
        "help",
        "http",
        "https",
        "into",
        "its",
        "just",
        "known",
        "latest",
        "library",
        "lightweight",
        "like",
        "made",
        "make",
        "master",
        "modern",
        "more",
        "most",
        "new",
        "not",
        "now",
        "official",
        "old",
        "one",
        "open",
        "other",
        "our",
        "out",
        "own",
        "powerful",
        "program",
        "project",
        "repo",
        "repository",
        "revision",
        "simple",
        "small",
        "software",
        "some",
        "source",
        "support",
        "that",
        "the",
        "their",
        "this",
        "tool",
        "toward",
        "use",
        "used",
        "user",
        "using",
        "various",
        "version",
        "very",
        "was",
        "way",
        "web",
        "which",
        "will",
        "with",
        "without",
        "work",
        "working",
        "write",
        "written",
        "www",
        "you",
        "your",
    ];
    let mut spaced = String::new();
    let mut before = ' ';
    for c in text.chars() {
        // "TorrentTrader" is two words, "BitTorrent" one that people know.
        if before.is_lowercase() && c.is_uppercase() {
            spaced.push(' ');
        }
        spaced.push(c);
        before = c;
    }
    let spaced = spaced.to_lowercase().replace("bit torrent", "bittorrent");
    let mut words: Vec<String> = Vec::new();
    for word in spaced.split(|c: char| !c.is_alphanumeric()) {
        let is_plural = word.len() > 4 && word.ends_with('s') && !word.ends_with("ss");
        let word = if is_plural {
            &word[..word.len() - 1]
        } else {
            word
        };
        let is_number = word.chars().all(|c| c.is_ascii_digit());
        if word.chars().count() >= 3
            && !is_number
            && !EMPTY.contains(&word)
            && !words.iter().any(|known| known == word)
        {
            words.push(word.to_string());
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::Answer;
    use serde_json::json;

    #[test]
    fn words_say_what_it_is() {
        let about =
            "TorrentTrader is a simple BitTorrent tracker, written in PHP. Trackers for you!";
        assert_eq!(
            words_of(about),
            ["torrent", "trader", "bittorrent", "tracker", "php"]
        );
        assert_eq!(
            words_of("The 2024 \u{8fd9}\u{662f}\u{4e2a}"),
            ["\u{8fd9}\u{662f}\u{4e2a}"]
        );
    }

    struct GitHub;

    impl Graph for GitHub {
        fn ask(&self, query: &str) -> Result<Answer, String> {
            let node = |name: &str, about: &str, topics: &[&str]| {
                let topics: Vec<Value> = topics
                    .iter()
                    .map(|topic| json!({ "topic": { "name": topic } }))
                    .collect();
                json!({ "nameWithOwner": name, "description": about, "stargazerCount": 5,
                    "primaryLanguage": { "name": "PHP" }, "repositoryTopics": { "nodes": topics } })
            };
            let mut data = json!({});
            if query.contains("like: repository") {
                if query.contains("nobody") {
                    return Ok(Answer {
                        data,
                        problem: None,
                    });
                }
                data["like"] = node(
                    "old/tracker",
                    "A bittorrent tracker in php",
                    &["private-tracker"],
                );
            }
            for i in 0..query.matches(": search(").count() {
                let rare = query.contains("private-tracker") && i == 0;
                data[format!("l{i}")] = json!({
                    "repositoryCount": if rare { 50 } else { 90_000 },
                    "nodes": [
                        node("old/tracker", "itself", &["private-tracker"]),
                        node("a/words", "Another bittorrent tracker in php", &[]),
                        node("a/close", "bittorrent tracker", &["private-tracker"]),
                        node("a/gps", "A php page about cats", &[]),
                        node("a/awesome-tracker", "bittorrent tracker", &["private-tracker"]),
                    ],
                });
            }
            Ok(Answer {
                data,
                problem: None,
            })
        }
    }

    #[test]
    fn the_closest_come_first_and_say_why() {
        let asked = Name::parse("old/tracker").unwrap();
        let found = search(&GitHub, &asked, "is:public", 9).unwrap();
        let names: Vec<String> = found.iter().map(|like| like.name.to_string()).collect();
        assert_eq!(names, ["a/close", "a/words"]);
        assert_eq!(found[0].shares, ["private-tracker", "bittorrent"]);
        assert_eq!(search(&GitHub, &asked, "is:public", 1).unwrap().len(), 1);
        let nobody = Name::parse("nobody/here").unwrap();
        assert!(
            search(&GitHub, &nobody, "", 9)
                .unwrap_err()
                .contains("nobody/here")
        );
    }
}
