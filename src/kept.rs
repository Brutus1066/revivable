//! The shortlist: projects someone wants to come back to, with what was true
//! that day, so that revivable can say what changed.

use crate::kinds;
use crate::name::Name;
use crate::report::{Item, count, label, verdict_id, verdict_of};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MOST: usize = 100;
pub const NO_NEWS: &str = "nothing new";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Kept {
    pub name: String,
    /// The day it was kept.
    pub day: String,
    pub stars: u64,
    pub verdict: String,
    /// The last commit by a person.
    pub last_commit: Option<String>,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Written {
    kept: Vec<Kept>,
}

/// Read again before every change, so that two windows do not undo each other.
#[derive(Clone, Debug)]
pub struct Shortlist {
    path: PathBuf,
}

impl Shortlist {
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// `REVIVABLE_KEPT`, or next to your own kinds.
    pub fn usual() -> Result<Self, String> {
        let set = std::env::var_os("REVIVABLE_KEPT").filter(|path| !path.is_empty());
        set.map(PathBuf::from)
            .or_else(|| Some(kinds::folder()?.join("kept.json")))
            .map(Self::at)
            .ok_or_else(|| "there is no home folder to keep the shortlist in".into())
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn read(&self) -> Result<Vec<Kept>, String> {
        let wrong = |why: String| format!("{}: {why}", self.path.display());
        match std::fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str::<Written>(&text)
                .map(|written| written.kept)
                .map_err(|e| wrong(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(wrong(e.to_string())),
        }
    }

    /// Whole or not at all: a half-written list would be a lost one.
    fn write(&self, kept: Vec<Kept>) -> Result<(), String> {
        let wrong = |e: std::io::Error| format!("{}: {e}", self.path.display());
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder).map_err(wrong)?;
        }
        let text = serde_json::to_string_pretty(&Written { kept }).map_err(|e| e.to_string())?;
        let new = self.path.with_extension("new");
        std::fs::write(&new, text + "\n").map_err(wrong)?;
        std::fs::rename(&new, &self.path).map_err(wrong)
    }

    /// `false` when it was there already; then the old day stays.
    pub fn add(&self, item: &Item) -> Result<bool, String> {
        let mut kept = self.read()?;
        if place(&kept, &item.name()).is_some() {
            return Ok(false);
        }
        if kept.len() >= MOST {
            return Err(format!("the shortlist is full: it holds {MOST} projects"));
        }
        let project = &item.evidence.project;
        kept.push(Kept {
            name: item.name(),
            day: item.today.clone(),
            stars: project.stars,
            verdict: verdict_id(item.decision.verdict),
            last_commit: project.last_by_person().map(|commit| commit.day.clone()),
            archived: project.is_archived,
        });
        self.write(kept).map(|()| true)
    }

    /// `false` when it was not there.
    pub fn remove(&self, name: &str) -> Result<bool, String> {
        let mut kept = self.read()?;
        let Some(place) = place(&kept, name) else {
            return Ok(false);
        };
        kept.remove(place);
        self.write(kept).map(|()| true)
    }
}

/// GitHub's names do not care about upper and lower case.
pub fn place(kept: &[Kept], name: &str) -> Option<usize> {
    kept.iter()
        .position(|one| one.name.eq_ignore_ascii_case(name))
}

impl Kept {
    pub fn parsed(&self) -> Option<Name> {
        Name::parse(&self.name).ok()
    }

    /// What is different now, in the order of what matters most.
    pub fn changes(&self, item: &Item) -> Vec<String> {
        let project = &item.evidence.project;
        let mut changes = Vec::new();
        // What could not be read has not changed.
        if item.is_read() {
            if let Some(before) = verdict_of(&self.verdict)
                && before != item.decision.verdict
            {
                let (before, now) = (label(before), label(item.decision.verdict));
                changes.push(format!("was \"{before}\", now \"{now}\""));
            }
            let last = project.last_by_person().map(|commit| &commit.day);
            if last > self.last_commit.as_ref() {
                changes.push("new commits".into());
            }
        }
        if project.is_archived && !self.archived {
            changes.push("archived by its owner".into());
        }
        if !item.name().eq_ignore_ascii_case(&self.name) {
            changes.push(format!("was called {}", self.name));
        }
        if project.stars > self.stars {
            changes.push(format!(
                "{} more",
                count(project.stars - self.stars, "star")
            ));
        }
        changes
    }

    pub fn news(&self, item: &Item) -> String {
        let changes = self.changes(item);
        if changes.is_empty() {
            format!("{NO_NEWS} since you kept it on {}", self.day)
        } else {
            format!("since {}: {}", self.day, changes.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::{Commit, Evidence, Project, decide};

    fn item(stars: u64, day: &str) -> Item {
        let evidence = Evidence {
            project: Project {
                name: Name::parse("ann/tool").ok(),
                stars,
                licence: Some("MIT".into()),
                commits: vec![Commit {
                    sha: "a".into(),
                    day: day.into(),
                    title: "x".into(),
                    is_bot: false,
                }],
                ..Project::default()
            },
            ..Evidence::default()
        };
        Item {
            decision: decide(&evidence, "2025-12-31"),
            evidence,
            tag: None,
            news: None,
            rank: 0,
            today: "2026-12-31".into(),
        }
    }

    #[test]
    fn keeps_once_and_says_what_changed() {
        let folder = tempfile::tempdir().unwrap();
        let list = Shortlist::at(folder.path().join("new").join("kept.json"));
        assert_eq!(list.read().unwrap(), []);
        let quiet = item(5, "2019-01-01");
        assert!(list.add(&quiet).unwrap());
        assert!(!list.add(&quiet).unwrap());
        let kept = list.read().unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(
            kept[0].news(&quiet),
            "nothing new since you kept it on 2026-12-31"
        );
        let news = kept[0].news(&item(7, "2026-12-30"));
        assert!(
            news.starts_with("since 2026-12-31: was \"Worth a look\", now \"Still active\""),
            "{news}"
        );
        assert!(news.ends_with("new commits, 2 stars more"), "{news}");
        // Not read is not the same as changed.
        let mut unread = item(5, "2019-01-01");
        unread.evidence.project.commits.clear();
        unread.evidence.problem = Some("cut off".into());
        assert!(kept[0].changes(&unread).is_empty());
        assert!(list.remove("Ann/Tool").unwrap());
        assert!(!list.remove("ann/tool").unwrap());
    }

    #[test]
    fn a_broken_list_is_never_overwritten() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("kept.json");
        std::fs::write(&path, "{ \"kept\": [ oops").unwrap();
        let list = Shortlist::at(path.clone());
        assert!(list.add(&item(5, "2019-01-01")).is_err() && list.remove("ann/tool").is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "{ \"kept\": [ oops");
    }
}
