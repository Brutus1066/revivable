//! What revivable can be asked, answered the same way for the command line,
//! the full-screen view and AI tools.

use crate::collect::{self, Filter, at_once};
use crate::date::{today, years_before};
use crate::github::{Api, Graph, HOW_TO_LOG_IN, NoLogin};
use crate::kept::{Kept, Shortlist};
use crate::kinds::Kind;
use crate::like::{self, Pulse};
use crate::manifest::{self, Need};
use crate::name::Name;
use crate::registry::{self, Http, Usage, Web};
use crate::report::Item;
use crate::saved::Place;
use crate::verdict::{Ask, Evidence, Verdict, decide};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Sort {
    /// Most new issues and pull requests in the last year first.
    #[default]
    Wanted,
    Stars,
    /// Most package downloads first.
    Used,
    /// The newest request for a maintainer first, then the newest commit.
    New,
}

#[derive(Clone, Debug)]
pub enum Request {
    /// A mix of some kinds.
    Find {
        kinds: Vec<&'static Kind>,
        filter: Filter,
        /// Instead of the number each kind has.
        min_stars: Option<u64>,
        skip: usize,
        limit: usize,
    },
    Search {
        filter: Filter,
        limit: usize,
    },
    /// Projects whose owner asks for a maintainer.
    Wanted {
        filter: Filter,
        skip: usize,
        limit: usize,
    },
    /// Quiet projects among someone's stars: not pushed since `day`, or archived.
    Stars {
        user: Option<String>,
        day: String,
        limit: usize,
    },
    /// What the package files in a folder need.
    Deps {
        folder: PathBuf,
        limit: usize,
    },
    Check(Vec<Name>),
    /// Projects that say the same about themselves.
    Like {
        name: Name,
        language: Option<String>,
        pulse: Pulse,
        limit: usize,
    },
    /// The shortlist, and what changed since.
    Kept(Shortlist),
}

impl Request {
    /// What people most likely want to see first.
    pub fn usual_sort(&self) -> Sort {
        match self {
            Self::Wanted { .. } => Sort::Stars,
            _ => Sort::Wanted,
        }
    }
}

pub enum Event {
    /// How many projects will be looked at.
    Total(usize),
    Found(Box<Item>),
    /// One that was looked at, but does not belong in the list.
    LeftOut,
}

#[derive(Default)]
pub struct Outcome {
    pub items: Vec<Item>,
    /// What the user should know about the list as a whole.
    pub notes: Vec<String>,
    /// For the JSON output, next to the projects.
    pub more: Value,
    /// Where the next page starts, when there may be one.
    pub next: Option<usize>,
    /// Something could not be looked at, so a clean list proves less.
    pub is_partial: bool,
}

pub struct Engine {
    graph: Box<dyn Graph + Send>,
    /// Without it, no package registry is asked.
    web: Option<Box<dyn Web + Send>>,
    /// The ready-made list that `wanted` reads instead of asking GitHub.
    saved: Option<Place>,
    is_logged_in: bool,
    today: String,
}

struct Candidate {
    name: Name,
    tag: Option<String>,
    usage: Option<Usage>,
    ask: Option<Ask>,
    kept: Option<Kept>,
    rank: usize,
}

impl Candidate {
    fn new(name: Name) -> Self {
        Self {
            name,
            tag: None,
            usage: None,
            ask: None,
            kept: None,
            rank: 0,
        }
    }
}

/// READMEs to read at once when some more are needed to fill a list.
const READ_AT_LEAST: usize = 24;

type Listener<'a> = &'a (dyn Fn(Event) + Sync);

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Wanted => Self::Stars,
            Self::Stars => Self::Used,
            Self::Used => Self::New,
            Self::New => Self::Wanted,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Wanted => "wanted",
            Self::Stars => "stars",
            Self::Used => "used",
            Self::New => "new",
        }
    }
}

impl Engine {
    pub fn new(token: String, asks_registries: bool) -> Self {
        let web = asks_registries.then(|| Box::new(Http::default()) as Box<dyn Web + Send>);
        Self::with(Box::new(Api::new(token)), web, today())
    }

    pub fn with(
        graph: Box<dyn Graph + Send>,
        web: Option<Box<dyn Web + Send>>,
        today: String,
    ) -> Self {
        Self {
            graph,
            web,
            saved: None,
            is_logged_in: true,
            today,
        }
    }

    /// Knows only the list that is made every Monday.
    pub fn without_login() -> Self {
        Self {
            is_logged_in: false,
            ..Self::with(Box::new(NoLogin), None, today())
        }
        .with_saved(Place::Public(Box::new(Http::default())))
    }

    pub fn with_saved(self, place: Place) -> Self {
        Self {
            saved: Some(place),
            ..self
        }
    }

    /// The oldest day of an issue for `wanted`. The weekly list has its own
    /// limit, so there it only counts when someone names one.
    pub fn asked_since(&self, years: Option<u32>) -> String {
        match (years, &self.saved) {
            (None, Some(_)) => String::new(),
            _ => years_before(&self.today, years.unwrap_or(2)),
        }
    }

    pub fn is_logged_in(&self) -> bool {
        self.is_logged_in
    }

    pub fn today(&self) -> &str {
        &self.today
    }

    /// `on` hears of every project as soon as it is known, from any thread.
    pub fn run(&self, request: &Request, sort: Sort, on: Listener) -> Result<Outcome, String> {
        if let (
            Some(place),
            Request::Wanted {
                filter,
                skip,
                limit,
            },
        ) = (&self.saved, request)
        {
            let mut outcome = listed(place, filter, *skip, *limit, sort)?;
            if !self.is_logged_in {
                let hint = "Log in with gh auth login to ask GitHub itself, and for all the rest.";
                outcome.notes.push(hint.into());
            }
            return Ok(outcome);
        }
        if !self.is_logged_in {
            // Before a long look at the registries that would lead nowhere.
            return Err(HOW_TO_LOG_IN.into());
        }
        let mut outcome = match request {
            Request::Find {
                kinds,
                filter,
                min_stars,
                skip,
                limit,
            } => self.find(kinds, filter, *min_stars, *skip, *limit, on),
            Request::Search { filter, limit } => self.search(filter, *limit, on),
            Request::Wanted {
                filter,
                skip,
                limit,
            } => self.wanted(filter, *skip, *limit, sort, on),
            Request::Stars { user, day, limit } => self.stars(user.as_deref(), day, *limit, on),
            Request::Deps { folder, limit } => self.deps(folder, *limit, on),
            Request::Like {
                name,
                language,
                pulse,
                limit,
            } => self.like(name, language.as_deref(), *pulse, *limit, on),
            Request::Kept(list) => self.kept(list, on),
            Request::Check(names) => {
                let asks = collect::asks_in_issues(self.graph.as_ref(), names)?;
                let candidates = names
                    .iter()
                    .zip(asks)
                    .map(|(name, ask)| Candidate {
                        ask,
                        ..Candidate::new(name.clone())
                    })
                    .collect();
                let items = self.look_at(candidates, on, |_| true)?;
                Ok(Outcome {
                    items,
                    ..Outcome::default()
                })
            }
        }?;
        arrange(&mut outcome.items, sort);
        Ok(outcome)
    }

    /// Looks closely at all of them, and gives them all back. `on` only hears
    /// of those that `keep` wants.
    fn look_at(
        &self,
        candidates: Vec<Candidate>,
        on: Listener,
        keep: impl Fn(&Item) -> bool + Sync,
    ) -> Result<Vec<Item>, String> {
        on(Event::Total(candidates.len()));
        let since = years_before(&self.today, 1);
        let batches: Vec<&[Candidate]> = candidates.chunks(collect::PROJECTS_PER_QUERY).collect();
        let answers = at_once(&batches, |batch| {
            let names: Vec<Name> = batch.iter().map(|c| c.name.clone()).collect();
            let evidence = collect::assess(self.graph.as_ref(), &names, &since)?;
            let judged = evidence
                .into_iter()
                .zip(*batch)
                .filter_map(|(evidence, candidate)| {
                    let item = self.judge(evidence?, candidate, &since);
                    if keep(&item) {
                        on(Event::Found(Box::new(item.clone())));
                    } else {
                        on(Event::LeftOut);
                    }
                    Some(item)
                });
            Ok(judged.collect::<Vec<Item>>())
        });
        let answers: Result<Vec<Vec<Item>>, String> = answers.into_iter().collect();
        let mut items: Vec<Item> = Vec::new();
        for item in answers?.into_iter().flatten() {
            // A renamed project can be asked for under both names.
            if !items.iter().any(|known| known.name() == item.name()) {
                items.push(item);
            }
        }
        Ok(items)
    }

    fn judge(&self, mut evidence: Evidence, candidate: &Candidate, since: &str) -> Item {
        let project = &mut evidence.project;
        if candidate.ask.is_some() {
            project.ask.clone_from(&candidate.ask);
        }
        evidence.usage = candidate.usage.clone().or_else(|| {
            let web = self.web.as_deref()?;
            registry::usage(web, &project.packages, project.name.as_ref()?)
        });
        let mut item = Item {
            decision: decide(&evidence, since),
            evidence,
            tag: candidate.tag.clone(),
            news: None,
            rank: candidate.rank,
            today: self.today.clone(),
        };
        if let Some(kept) = &candidate.kept {
            item.news = Some(kept.news(&item));
        }
        item
    }

    fn like(
        &self,
        name: &Name,
        language: Option<&str>,
        pulse: Pulse,
        limit: usize,
        on: Listener,
    ) -> Result<Outcome, String> {
        let mut qualifiers = String::from("is:public stars:>=1");
        match pulse {
            Pulse::Any => {}
            Pulse::Active => {
                qualifiers += &format!(" pushed:>={}", years_before(&self.today, 1));
            }
            Pulse::Quiet => qualifiers += &format!(" pushed:<{}", years_before(&self.today, 3)),
        }
        if let Some(language) = language {
            qualifiers += &format!(" language:\"{}\"", language.replace(['"', '\\'], ""));
        }
        let found = like::search(self.graph.as_ref(), name, &qualifiers, limit)?;
        let candidates = found
            .into_iter()
            .enumerate()
            .map(|(rank, like)| Candidate {
                tag: Some(like.shares.join(", ")),
                rank,
                ..Candidate::new(like.name)
            })
            .collect();
        let items = self.look_at(candidates, on, |_| true)?;
        let note = if items.is_empty() {
            format!("Nothing else on GitHub says enough of what {name} says about itself.")
        } else {
            format!(
                "Like {name}, by shared topics and words. In each group the closest come first."
            )
        };
        Ok(Outcome {
            items,
            notes: vec![note],
            more: json!({ "like": name.to_string() }),
            ..Outcome::default()
        })
    }

    fn kept(&self, list: &Shortlist, on: Listener) -> Result<Outcome, String> {
        let kept = list.read()?;
        let all = kept.len();
        if all == 0 {
            return Ok(Outcome {
                notes: vec![
                    "Your shortlist is empty. Press f on a project, or type: revivable keep \
                     OWNER/NAME"
                        .into(),
                ],
                ..Outcome::default()
            });
        }
        let candidates = kept
            .into_iter()
            .enumerate()
            .filter_map(|(rank, kept)| {
                Some(Candidate {
                    kept: Some(kept.clone()),
                    rank,
                    ..Candidate::new(kept.parsed()?)
                })
            })
            .collect();
        let items = self.look_at(candidates, on, |_| true)?;
        let mut notes = Vec::new();
        let gone = all.saturating_sub(items.len());
        if gone > 0 {
            notes.push(format!(
                "{gone} of the {all} on your shortlist are no longer public on GitHub, or are there \
                 twice under an old and a new name."
            ));
        }
        Ok(Outcome {
            items,
            notes,
            ..Outcome::default()
        })
    }

    fn find(
        &self,
        kinds: &[&'static Kind],
        filter: &Filter,
        min_stars: Option<u64>,
        skip: usize,
        limit: usize,
        on: Listener,
    ) -> Result<Outcome, String> {
        let graph = self.graph.as_ref();
        let mixed = collect::search_kinds(graph, kinds, filter, min_stars, skip + limit)?;
        let found: Vec<Candidate> = mixed
            .found
            .into_iter()
            .skip(skip)
            .map(|(name, found_by)| Candidate {
                tag: Some(found_by),
                ..Candidate::new(name)
            })
            .collect();
        let is_full = found.len() == limit;
        let items = self.look_at(found, on, |_| true)?;
        let mut notes = Vec::new();
        if !items.is_empty() {
            let topics: usize = kinds.iter().map(|kind| kind.topics.len()).sum();
            let words: usize = kinds.iter().map(|kind| kind.words.len()).sum();
            let some = |count: usize, one: &str, many: &str| match count {
                1 => format!("1 {one}"),
                n => format!("{n} {many}"),
            };
            let mut note = format!(
                "A mix from {}",
                some(topics, "GitHub topic", "GitHub topics")
            );
            if words > 0 {
                let words = some(words, "search by words", "searches by words");
                note += &format!(" and {words}");
            }
            note += ".";
            if mixed.left_out > 0 {
                note += &format!(" Left out: {} lists, courses and the like.", mixed.left_out);
            }
            notes.push(note);
        }
        Ok(Outcome {
            items,
            notes,
            next: is_full.then_some(skip + limit),
            ..Outcome::default()
        })
    }

    fn search(&self, filter: &Filter, limit: usize, on: Listener) -> Result<Outcome, String> {
        let found = collect::search(self.graph.as_ref(), filter, limit)?;
        let total = found.total;
        let candidates = found
            .names
            .into_iter()
            .enumerate()
            .map(|(rank, name)| Candidate {
                rank,
                ..Candidate::new(name)
            })
            .collect();
        let items = self.look_at(candidates, on, |_| true)?;
        let shown = items.len() as u64;
        let mut notes = Vec::new();
        if (1..total).contains(&shown) {
            notes.push(format!("These are {shown} of {total}. --limit shows more."));
        }
        if found.left_out > 0 {
            notes.push(format!(
                "Left out: {} lists, courses and the like.",
                found.left_out
            ));
        }
        Ok(Outcome {
            items,
            notes,
            more: json!({ "total": total }),
            ..Outcome::default()
        })
    }

    fn wanted(
        &self,
        filter: &Filter,
        skip: usize,
        limit: usize,
        sort: Sort,
        on: Listener,
    ) -> Result<Outcome, String> {
        let asking = collect::search_asking(self.graph.as_ref(), filter, sort == Sort::New)?;
        let in_issues = asking.iter().filter(|asking| asking.ask.is_some()).count();
        let mut found: Vec<Candidate> = Vec::new();
        let mut at = skip.min(asking.len());
        while found.len() < limit && at < asking.len() {
            let end = asking
                .len()
                .min(at + (limit - found.len()).max(READ_AT_LEAST));
            let part = &asking[at..end];
            let unread: Vec<Name> = part
                .iter()
                .filter(|asking| asking.ask.is_none())
                .map(|asking| asking.name.clone())
                .collect();
            let mut answers = collect::confirm(self.graph.as_ref(), &unread)?.into_iter();
            for asking in part {
                let is_asking = asking.ask.is_some() || answers.next().unwrap_or(false);
                if found.len() == limit {
                    break;
                }
                at += 1;
                if is_asking {
                    found.push(Candidate {
                        ask: asking.ask.clone(),
                        ..Candidate::new(asking.name.clone())
                    });
                }
            }
        }
        let next = (at < asking.len()).then_some(at);
        let asks = |item: &Item| item.evidence.project.ask.is_some();
        let mut items = self.look_at(found, on, asks)?;
        items.retain(asks);
        let mut notes = Vec::new();
        if in_issues > 0 {
            let note = format!(
                "{in_issues} projects with {} or more stars have an open issue from their owner \
                 asking for a maintainer.",
                filter.min_stars
            );
            notes.push(note);
        }
        Ok(Outcome {
            items,
            notes,
            more: json!({ "asking_in_issues": in_issues, "made": self.today }),
            next,
            ..Outcome::default()
        })
    }

    fn stars(
        &self,
        user: Option<&str>,
        day: &str,
        limit: usize,
        on: Listener,
    ) -> Result<Outcome, String> {
        let starred = collect::starred(self.graph.as_ref(), user)?;
        let total = starred.len();
        let mut quiet = starred;
        quiet.retain(|star| star.is_archived || star.pushed.as_str() < day);
        quiet.sort_by_key(|star| Reverse(star.stars));
        let all_quiet = quiet.len();
        quiet.truncate(limit);
        let items = self.look_at(
            quiet.into_iter().map(|s| Candidate::new(s.name)).collect(),
            on,
            |_| true,
        )?;
        let mut note = format!(
            "{all_quiet} of {total} starred projects are archived or had no push since {day}."
        );
        if all_quiet > limit {
            note += " --limit shows more.";
        }
        Ok(Outcome {
            items,
            notes: vec![note],
            more: json!({ "starred": total, "quiet": all_quiet }),
            ..Outcome::default()
        })
    }

    fn deps(
        &self,
        folder: &std::path::Path,
        limit: usize,
        on: Listener,
    ) -> Result<Outcome, String> {
        let Some(web) = self.web.as_deref() else {
            return Err(
                "deps has to ask the package registries, which --github-only forbids".into(),
            );
        };
        let (needs, files) = manifest::needs(folder)?;
        if files.is_empty() {
            return Err(format!(
                "no package file in {}: looked for package.json, Cargo.toml, pyproject.toml, \
                 requirements.txt, composer.json, Gemfile and go.mod",
                folder.display()
            ));
        }
        let total = needs.len();
        let looked_at = &needs[..total.min(limit)];
        let found = at_once(looked_at, |need| match need {
            Need::Repository(name) => Ok(Some((name.clone(), None))),
            Need::Package(package) => registry::look_up(web, package).map(|found| {
                let found = found?;
                Some((found.homes.first()?.clone(), Some(found.usage)))
            }),
        });
        let mut candidates: Vec<Candidate> = Vec::new();
        let (mut without_home, mut failed) = (Vec::new(), Vec::new());
        for (need, found) in looked_at.iter().zip(found) {
            match found {
                Ok(Some((name, usage))) => {
                    match candidates.iter_mut().find(|c| c.name == name) {
                        // Several packages from one project.
                        Some(known) => {
                            let tag = known.tag.get_or_insert_default();
                            *tag += &format!(", {}", need.label());
                        }
                        None => candidates.push(Candidate {
                            tag: Some(need.label()),
                            usage,
                            ..Candidate::new(name)
                        }),
                    }
                }
                Ok(None) => without_home.push(need.label()),
                Err(_) => failed.push(need.label()),
            }
        }
        let looked_up = candidates.len();
        let mut items = self.look_at(candidates, on, needs_attention)?;
        let gone = looked_up.saturating_sub(items.len());
        let healthy = items.len();
        let is_unclear = |item: &Item| item.decision.verdict == Verdict::Unclear;
        let is_partial = !failed.is_empty() || total > limit || items.iter().any(is_unclear);
        items.retain(needs_attention);
        let healthy = healthy - items.len();
        let mut notes = vec![format!(
            "{total} direct dependencies in {}: {} to look at, {healthy} active.",
            files.join(" and "),
            items.len()
        )];
        let mut say = |list: &[String], what: &str| {
            if !list.is_empty() {
                notes.push(format!("{what}: {}", list.join(", ")));
            }
        };
        say(
            &without_home,
            "No public GitHub project named by the registry",
        );
        say(&failed, "The registry did not answer, so not checked");
        if gone > 0 {
            notes.push(format!(
                "{gone} lead to a project that is no longer on GitHub, or was renamed."
            ));
        }
        if total > limit {
            notes.push(format!(
                "Only the first {limit} were checked. --limit checks more."
            ));
        }
        Ok(Outcome {
            items,
            notes,
            more: json!({
                "files": files, "dependencies": total, "active": healthy,
                "without_github_project": without_home, "not_checked": failed,
            }),
            is_partial,
            next: None,
        })
    }
}

/// A dependency you may want to replace or help.
fn needs_attention(item: &Item) -> bool {
    item.decision.verdict != Verdict::StillActive
        || item
            .evidence
            .usage
            .as_ref()
            .is_some_and(|u| u.deprecated.is_some())
}

/// `wanted` from a list that was made earlier.
fn listed(
    place: &Place,
    filter: &Filter,
    skip: usize,
    limit: usize,
    sort: Sort,
) -> Result<Outcome, String> {
    let mut list = place.read()?;
    let languages = list.languages();
    list.keep(filter);
    let total = list.items.len();
    arrange(&mut list.items, sort);
    let items: Vec<Item> = list.items.into_iter().skip(skip).take(limit).collect();
    let end = skip.saturating_add(items.len());
    let mut notes = vec![format!(
        "From the list of {}. It has {total} of these.",
        list.made
    )];
    if total == 0 && filter.language.is_some() {
        notes.push(format!("Its languages: {}.", languages.join(", ")));
    }
    Ok(Outcome {
        items,
        notes,
        more: json!({ "made": list.made, "total": total }),
        next: (end < total).then_some(end),
        ..Outcome::default()
    })
}

pub fn arrange(items: &mut [Item], sort: Sort) {
    items.sort_by_cached_key(|item| {
        let evidence = &item.evidence;
        let project = &evidence.project;
        let first = match sort {
            Sort::Wanted => {
                let votes: u64 = evidence.wishes.iter().map(|wish| wish.votes).sum();
                // Where closeness counts, it counts before demand.
                (
                    u64::MAX - item.rank as u64,
                    project.demand.asked() + votes,
                    String::new(),
                )
            }
            Sort::Stars => (0, 0, String::new()),
            Sort::Used => (0, a_month(evidence), String::new()),
            Sort::New => {
                let asked = project.ask.as_ref().and_then(|ask| ask.issue.as_ref());
                let commit = project.last_by_person().map(|commit| &commit.day);
                (
                    0,
                    0,
                    asked
                        .map(|(day, _)| day)
                        .or(commit)
                        .cloned()
                        .unwrap_or_default(),
                )
            }
        };
        (item.decision.verdict, Reverse((first, project.stars)))
    });
}

fn a_month(evidence: &Evidence) -> u64 {
    let downloads = evidence.usage.as_ref().and_then(|usage| usage.downloads);
    downloads.map_or(0, |downloads| downloads.a_month())
}

/// A different corner of GitHub each time: three kinds, and how many to skip.
pub fn surprise(kinds: &'static [Kind], seed: u64) -> (Vec<&'static Kind>, usize) {
    // xorshift; good enough to pick a card.
    let mut state = seed | 1;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let mut left: Vec<&'static Kind> = kinds.iter().collect();
    let picked = (0..3.min(left.len()))
        .map(|_| left.swap_remove(next(left.len())))
        .collect();
    (picked, next(40))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::all;

    #[test]
    fn surprises_are_valid_and_differ() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..200 {
            let (kinds, skip) = surprise(all(), seed * 7919);
            assert_eq!(kinds.len(), 3);
            assert!(kinds[0] != kinds[1] && kinds[1] != kinds[2] && kinds[0] != kinds[2]);
            assert!(skip < 40);
            seen.insert((kinds[0].name, kinds[1].name, kinds[2].name, skip));
        }
        assert!(seen.len() > 80, "{}", seen.len());
    }
}
