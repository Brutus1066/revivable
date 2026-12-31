//! Turns the evidence into one answer. No network.

use crate::name::Name;
use crate::notice::Notice;
use crate::registry::{Package, Usage};

/// A successor needs this many stars, so that a private copy with some new
/// commits does not count as one.
const MIN_STARS: u64 = 10;
/// And one for every this many stars of the project: 28 stars do not take over
/// from 268,000.
const STARS_PER_STAR: u64 = 1000;
const MIN_AHEAD: u64 = 10;
/// With fewer recent commits than this, the last thing to happen may have been
/// the goodbye itself.
const LIVELY: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub day: String,
    pub title: String,
    pub is_bot: bool,
}

/// How many, or `is_more` when only the newest were read and all of them count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub count: u64,
    pub is_more: bool,
}

/// What people other than bots did in the last year, whether or not anyone
/// answered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Demand {
    pub issues: Tally,
    pub pulls: Tally,
    pub forks: Tally,
}

impl Demand {
    /// For sorting. Forks are left out: many are made and never touched.
    pub fn asked(&self) -> u64 {
        self.issues.count + self.pulls.count
    }
}

/// What the main folder holds that makes starting easier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub tests: bool,
    pub ci: bool,
    pub container: bool,
}

/// The owner's own request for someone to help or take over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub quote: String,
    /// The day and number of the issue; a README has neither.
    pub issue: Option<(String, u64)>,
}

/// An open issue that people voted for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wish {
    pub number: u64,
    pub title: String,
    pub votes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
    pub name: Option<Name>,
    pub description: String,
    /// The first sentence of the README, for a project without a description.
    pub opening: Option<String>,
    pub stars: u64,
    pub open_issues: u64,
    pub size_kb: u64,
    pub language: Option<String>,
    /// GitHub's SPDX name. `NOASSERTION` means a file it does not recognise.
    pub licence: Option<String>,
    pub is_archived: bool,
    /// Only a http or https address.
    pub homepage: Option<String>,
    pub topics: Vec<String>,
    pub demand: Demand,
    pub setup: Setup,
    pub parent: Option<Name>,
    /// The day it began.
    pub created: Option<String>,
    /// The day anything was last pushed, to any branch and by anyone.
    pub pushed: Option<String>,
    /// People GitHub knows to have contributed.
    pub people: u64,
    pub ask: Option<Ask>,
    /// Packages its own files say it publishes, not yet looked up.
    pub packages: Vec<Package>,
    /// The newest on the default branch, newest first. Those of `branch` stand
    /// before them.
    pub commits: Vec<Commit>,
    /// Where people work when the default branch is quiet.
    pub branch: Option<String>,
    pub has_more_commits: bool,
    /// Commits by year, from the first year with any. Empty when not known.
    pub years: Vec<(u32, u64)>,
    /// Day and tag.
    pub release: Option<(String, String)>,
    pub notice: Option<Notice>,
}

impl Project {
    /// What it is, in the owner's words. Empty when they say nothing.
    pub fn about(&self) -> String {
        match &self.opening {
            Some(opening) if self.description.is_empty() => format!("README: \"{opening}\""),
            _ => self.description.clone(),
        }
    }

    pub fn last_by_person(&self) -> Option<&Commit> {
        self.commits.iter().find(|commit| !commit.is_bot)
    }

    /// Someone is working on it, whatever an old notice says.
    pub fn is_lively(&self, since: &str) -> bool {
        let recent = self
            .commits
            .iter()
            .filter(|commit| !commit.is_bot && commit.day.as_str() >= since)
            .count();
        let has_release = self
            .release
            .as_ref()
            .is_some_and(|(day, _)| day.as_str() >= since);
        let says_stopped = self.notice.is_some();
        !self.is_archived && (recent >= LIVELY || (!says_stopped && (recent > 0 || has_release)))
    }
}

/// How another repository is connected to this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    /// The README sends people there.
    ReadmePoints,
    /// This project is a fork of it.
    Original,
    /// Not a fork on GitHub, but it contains this project's commits.
    SameHistory,
    Fork {
        ahead: Option<u64>,
    },
    /// Its README names this project, which proves little.
    NamesIt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relative {
    pub name: Name,
    pub stars: u64,
    pub is_archived: bool,
    /// The last commit by a person.
    pub day: Option<String>,
    pub tie: Tie,
}

impl Relative {
    fn is_active(&self, since: &str) -> bool {
        !self.is_archived && self.day.as_deref().is_some_and(|day| day >= since)
    }

    fn carries_on(&self, project_stars: u64, since: &str) -> bool {
        let min_stars = MIN_STARS.max(project_stars / STARS_PER_STAR);
        self.is_active(since)
            && match self.tie {
                Tie::ReadmePoints | Tie::Original => true,
                Tie::SameHistory => self.stars >= min_stars,
                Tie::Fork { ahead } => {
                    self.stars >= min_stars && ahead.is_some_and(|ahead| ahead >= MIN_AHEAD)
                }
                Tie::NamesIt => false,
            }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub number: u64,
    pub title: String,
    pub day: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evidence {
    pub project: Project,
    pub relatives: Vec<Relative>,
    /// Issues about the project's future, opened since it went quiet.
    pub questions: Vec<Question>,
    /// Open issues with the most votes.
    pub wishes: Vec<Wish>,
    /// Where its owner last pushed something else, and when.
    pub owner_seen: Option<(Name, String)>,
    pub usage: Option<Usage>,
    /// Something could not be read.
    pub problem: Option<String>,
}

/// In the order a search shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// The owner is looking for someone to help or take over.
    OwnerAsks,
    WorthALook,
    NoClearLicence,
    MovedOn,
    StillActive,
    Unclear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub verdict: Verdict,
    /// Why, in a sentence or two.
    pub reason: String,
    /// Who carries it on.
    pub successors: Vec<Relative>,
    /// Active relatives that are not proven successors.
    pub leads: Vec<Relative>,
}

/// `since` is the day from which activity counts as recent.
pub fn decide(evidence: &Evidence, since: &str) -> Decision {
    let mut relatives = evidence.relatives.clone();
    relatives.retain(|relative| relative.is_active(since));
    relatives.sort_by_key(|relative| {
        let is_pointed_to = relative.tie == Tie::ReadmePoints;
        (!is_pointed_to, std::cmp::Reverse(relative.stars))
    });
    let stars = evidence.project.stars;
    let (successors, leads): (Vec<_>, Vec<_>) = relatives
        .into_iter()
        .partition(|r| r.carries_on(stars, since));
    let (verdict, reason) = judge(evidence, since, &successors, &leads);
    Decision {
        verdict,
        reason,
        successors,
        leads,
    }
}

fn has_licence(project: &Project) -> bool {
    !matches!(project.licence.as_deref(), None | Some("NOASSERTION"))
}

fn judge(
    evidence: &Evidence,
    since: &str,
    successors: &[Relative],
    leads: &[Relative],
) -> (Verdict, String) {
    let project = &evidence.project;
    if let Some(next) = successors.iter().find(|r| r.tie == Tie::ReadmePoints) {
        let reason = format!("Its README sends people to {}, which is active.", next.name);
        return (Verdict::MovedOn, reason);
    }
    if project.ask.is_some()
        && !project.is_archived
        && (project.is_lively(since) || successors.is_empty())
    {
        let mut reason = String::from(
            "Its owner asks for a maintainer. Read the request: it may be for a part of the work.",
        );
        if !has_licence(project) {
            reason += " GitHub finds no clear licence, so ask about that too.";
        }
        return (Verdict::OwnerAsks, reason);
    }
    if project.is_lively(since) {
        let place = match &project.branch {
            Some(branch) => format!(", on its branch {branch}"),
            None => String::new(),
        };
        let reason = format!("People have worked on it in the last year{place}.");
        return (Verdict::StillActive, reason);
    }
    if project.notice.as_ref().is_some_and(|n| n.moved_away) {
        let reason = "Its README points to a successor outside GitHub, which was not checked.";
        return (Verdict::MovedOn, reason.into());
    }
    if let Some(next) = successors.first() {
        let reason = match next.tie {
            Tie::Original => format!("It is a fork, and the original {} is active.", next.name),
            Tie::Fork { .. } => format!("The fork {} carries it on.", next.name),
            _ => format!("{} contains its commits and carries it on.", next.name),
        };
        return (Verdict::MovedOn, reason);
    }
    if let Some(problem) = &evidence.problem {
        let reason = format!("Not everything could be read: {problem}.");
        return (Verdict::Unclear, reason);
    }
    let Some(oldest) = project.commits.last() else {
        return (Verdict::Unclear, "It has no commits to read.".into());
    };
    let only_bots = project.last_by_person().is_none();
    if only_bots && project.has_more_commits && oldest.day.as_str() >= since {
        let reason = format!(
            "The newest {} commits are all automated.",
            project.commits.len()
        );
        return (Verdict::Unclear, reason);
    }
    let (verdict, reason) = match project.licence.as_deref() {
        None => (
            Verdict::NoClearLicence,
            "GitHub found no licence file. Without a licence, you may not reuse the code.",
        ),
        Some("NOASSERTION") => (
            Verdict::NoClearLicence,
            "GitHub does not recognise its licence. Read it before you start.",
        ),
        Some(_) if leads.is_empty() => (
            Verdict::WorthALook,
            "It is quiet, and no active successor was found.",
        ),
        Some(_) => (
            Verdict::WorthALook,
            "It is quiet, and nobody has clearly taken over. Look at the active ones below first.",
        ),
    };
    (verdict, reason.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINCE: &str = "2025-12-08";

    fn commit(day: &str, is_bot: bool) -> Commit {
        Commit {
            sha: "a".into(),
            day: day.into(),
            title: "t".into(),
            is_bot,
        }
    }

    fn quiet() -> Evidence {
        Evidence {
            project: Project {
                licence: Some("MIT".into()),
                commits: vec![commit("2020-01-01", false)],
                ..Project::default()
            },
            ..Evidence::default()
        }
    }

    fn relative(stars: u64, day: &str, tie: Tie) -> Relative {
        Relative {
            name: Name::parse("x/y").unwrap(),
            stars,
            is_archived: false,
            day: Some(day.into()),
            tie,
        }
    }

    fn verdict(evidence: &Evidence) -> Verdict {
        decide(evidence, SINCE).verdict
    }

    #[test]
    fn only_proof_makes_a_successor() {
        let with = |r: Relative| {
            let mut evidence = quiet();
            evidence.relatives.push(r);
            verdict(&evidence)
        };
        let fork = |ahead| Tie::Fork { ahead };
        let new = "2026-11-01";
        for tie in [
            Tie::SameHistory,
            fork(Some(10)),
            Tie::Original,
            Tie::ReadmePoints,
        ] {
            assert_eq!(with(relative(10, new, tie)), Verdict::MovedOn, "{tie:?}");
            let old = relative(5000, "2025-12-07", tie);
            assert_eq!(with(old), Verdict::WorthALook, "{tie:?}");
            let mut archived = relative(5000, new, tie);
            archived.is_archived = true;
            assert_eq!(with(archived), Verdict::WorthALook, "{tie:?}");
        }
        for weak in [
            relative(9, new, Tie::SameHistory),
            relative(9, new, fork(Some(500))),
            relative(5000, new, fork(Some(9))),
            relative(5000, new, fork(None)),
            relative(5000, new, Tie::NamesIt),
        ] {
            assert_eq!(with(weak), Verdict::WorthALook);
        }
    }

    #[test]
    fn a_tiny_fork_does_not_take_over_a_giant() {
        let mut evidence = quiet();
        evidence.project.stars = 268_014;
        let mut fork = relative(28, "2026-05-27", Tie::Fork { ahead: Some(152) });
        evidence.relatives = vec![fork.clone()];
        let decision = decide(&evidence, SINCE);
        assert_eq!(decision.verdict, Verdict::WorthALook);
        assert_eq!(decision.leads.len(), 1, "still shown");
        fork.stars = 268;
        evidence.relatives = vec![fork];
        assert_eq!(verdict(&evidence), Verdict::MovedOn);
        // The README's word counts, however small the new home is.
        evidence.relatives = vec![relative(0, "2026-05-27", Tie::ReadmePoints)];
        assert_eq!(verdict(&evidence), Verdict::MovedOn);
    }

    #[test]
    fn weak_relatives_are_still_shown() {
        let mut evidence = quiet();
        evidence.relatives = vec![
            relative(1, "2026-01-01", Tie::Fork { ahead: Some(3) }),
            relative(7, "2026-01-01", Tie::NamesIt),
            relative(99, "2019-01-01", Tie::SameHistory),
        ];
        let decision = decide(&evidence, SINCE);
        let stars: Vec<u64> = decision.leads.iter().map(|r| r.stars).collect();
        assert_eq!(stars, [7, 1]);
    }

    #[test]
    fn activity() {
        let mut evidence = quiet();
        let project =
            |e: &mut Evidence, day, is_bot| e.project.commits.insert(0, commit(day, is_bot));
        project(&mut evidence, "2026-01-01", true);
        assert_eq!(verdict(&evidence), Verdict::WorthALook, "bots do not count");
        project(&mut evidence, "2026-01-01", false);
        assert_eq!(verdict(&evidence), Verdict::StillActive);
        // The newest commit was the goodbye.
        evidence.project.notice = Some(Notice {
            quote: "q".into(),
            moved_to: vec![],
            moved_away: false,
        });
        assert_eq!(verdict(&evidence), Verdict::WorthALook);
        // An old notice on a project people work on.
        for _ in 0..4 {
            project(&mut evidence, "2026-02-01", false);
        }
        assert_eq!(verdict(&evidence), Verdict::StillActive);
        evidence.project.is_archived = true;
        assert_eq!(verdict(&evidence), Verdict::WorthALook);

        let mut evidence = quiet();
        evidence.project.release = Some(("2026-01-01".into(), "v1".into()));
        assert_eq!(verdict(&evidence), Verdict::StillActive);
    }

    #[test]
    fn gaps_are_never_worth_a_look() {
        let mut evidence = quiet();
        evidence.problem = Some("timeout".into());
        assert_eq!(verdict(&evidence), Verdict::Unclear);
        let mut evidence = quiet();
        evidence.project.commits.clear();
        assert_eq!(verdict(&evidence), Verdict::Unclear);
        let mut evidence = quiet();
        evidence.project.commits = vec![commit("2026-01-01", true)];
        evidence.project.has_more_commits = true;
        assert_eq!(verdict(&evidence), Verdict::Unclear);
    }

    #[test]
    fn licences() {
        for licence in [None, Some("NOASSERTION".to_string())] {
            let mut evidence = quiet();
            evidence.project.licence = licence;
            assert_eq!(verdict(&evidence), Verdict::NoClearLicence);
        }
    }
}
