//! Repository names, and finding them in text.

use std::fmt;

/// `OWNER/NAME` on github.com. GitHub ignores case, and so does comparing.
#[derive(Clone, Debug)]
pub struct Name {
    pub owner: String,
    pub repo: String,
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.owner.eq_ignore_ascii_case(&other.owner) && self.repo.eq_ignore_ascii_case(&other.repo)
    }
}

impl Eq for Name {}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.repo)
    }
}

impl Name {
    /// `OWNER/NAME` or any github.com page of the repository.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let wrong = || format!("{text:?} is not a repository; write it as OWNER/NAME");
        if text.contains("github.com/") {
            let is_address = ["https://", "http://", ""].iter().any(|scheme| {
                ["github.com/", "www.github.com/"]
                    .iter()
                    .any(|host| text.starts_with(&format!("{scheme}{host}")))
            });
            return links(text)
                .into_iter()
                .next()
                .filter(|_| is_address)
                .ok_or_else(wrong);
        }
        let (owner, repo) = text.split_once('/').ok_or_else(wrong)?;
        Self::new(owner, repo).ok_or_else(wrong)
    }

    pub fn new(owner: &str, repo: &str) -> Option<Self> {
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        let is_ok = (1..=100).contains(&owner.len())
            && (1..=100).contains(&repo.len())
            && !owner.starts_with('-')
            && owner.chars().all(is_owner_char)
            && repo.chars().all(is_repo_char)
            && repo != "."
            && repo != "..";
        is_ok.then(|| Self {
            owner: owner.into(),
            repo: repo.into(),
        })
    }
}

fn is_owner_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

fn is_repo_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.".contains(c)
}

/// github.com pages that look like `OWNER/NAME` but are not.
const NOT_OWNERS: [&str; 12] = [
    "apps",
    "about",
    "collections",
    "contact",
    "features",
    "login",
    "marketplace",
    "orgs",
    "settings",
    "sponsors",
    "topics",
    "user-attachments",
];

/// The repositories linked in a text, in order, each once.
pub fn links(text: &str) -> Vec<Name> {
    let mut found: Vec<Name> = Vec::new();
    for (at, host) in text.match_indices("github.com/") {
        // Not gist.github.com, docs.github.com or notgithub.com.
        let before = &text[..at];
        let before = before.strip_suffix("www.").unwrap_or(before);
        if before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
            continue;
        }
        let rest = &text[at + host.len()..];
        let owner_end = rest.find(|c| !is_owner_char(c)).unwrap_or(rest.len());
        let Some(after) = rest[owner_end..].strip_prefix('/') else {
            continue;
        };
        let repo_end = after.find(|c| !is_repo_char(c)).unwrap_or(after.len());
        let (owner, repo) = (&rest[..owner_end], after[..repo_end].trim_end_matches('.'));
        if NOT_OWNERS.contains(&owner.to_ascii_lowercase().as_str()) {
            continue;
        }
        if let Some(name) = Name::new(owner, repo)
            && !found.contains(&name)
        {
            found.push(name);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        for text in [
            "a/b",
            " a/b ",
            "github.com/a/b",
            "https://github.com/a/b/issues?q=1",
            "https://www.github.com/A/B.git",
        ] {
            assert_eq!(Name::parse(text), Name::parse("a/b"), "{text}");
            assert!(Name::parse(text).is_ok(), "{text}");
        }
        for text in [
            "",
            "a",
            "a/",
            "a/b/c",
            "a/..",
            "-x/b",
            "a/b\"",
            "https://gitlab.com/a/b",
            "https://evil.example/github.com/a/b",
            "https://github.com.evil.example/a/b",
        ] {
            assert!(Name::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn finds_links() {
        let text = "See [x](https://github.com/a/b). Or https://github.com/a/b/issues/1, \
                    github.com/c/d.js and www.github.com/e/f. Not https://gist.github.com/g/h, \
                    https://github.com/sponsors/i, notgithub.com/j/k or https://github.com/l.";
        let names: Vec<String> = links(text).iter().map(Name::to_string).collect();
        assert_eq!(names, ["a/b", "c/d.js", "e/f"]);
    }
}
