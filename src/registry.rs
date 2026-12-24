//! How much a package is really used, from the public package registries.
//! No login and no GitHub token is ever sent to them.

use crate::name::{Name, links};
use serde_json::Value;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_BODY: u64 = 32 * 1024 * 1024;
/// crates.io asks programs to send no more than one request a second.
const CRATES_PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registry {
    Npm,
    Crates,
    PyPi,
    Packagist,
    RubyGems,
}

impl Registry {
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Npm,
            Self::Crates,
            Self::PyPi,
            Self::Packagist,
            Self::RubyGems,
        ]
        .into_iter()
        .find(|registry| registry.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Crates => "crates.io",
            Self::PyPi => "PyPI",
            Self::Packagist => "Packagist",
            Self::RubyGems => "RubyGems",
        }
    }

    /// The package's own page.
    pub fn page(self, package: &str) -> String {
        let base = match self {
            Self::Npm => "https://www.npmjs.com/package/",
            Self::Crates => "https://crates.io/crates/",
            Self::PyPi => "https://pypi.org/project/",
            Self::Packagist => "https://packagist.org/packages/",
            Self::RubyGems => "https://rubygems.org/gems/",
        };
        format!("{base}{package}")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub registry: Registry,
    pub name: String,
}

impl Package {
    /// `None` for a name that could change the address it is put into.
    pub fn new(registry: Registry, name: &str) -> Option<Self> {
        let name = name.trim();
        let is_ok = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        let parts: Vec<&str> = match registry {
            Registry::Npm => match name.strip_prefix('@') {
                Some(scoped) => scoped.split('/').collect(),
                None => vec![name],
            },
            Registry::Packagist => name.split('/').collect(),
            _ => vec![name],
        };
        let wanted = match registry {
            Registry::Packagist => 2,
            Registry::Npm if name.starts_with('@') => 2,
            _ => 1,
        };
        let is_name =
            |part: &&str| !part.is_empty() && !part.starts_with('.') && part.chars().all(is_ok);
        (parts.len() == wanted && name.len() <= 214 && parts.iter().all(is_name)).then(|| Self {
            registry,
            name: name.into(),
        })
    }
}

/// What a registry says about a package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub package: Package,
    pub downloads: Option<Downloads>,
    /// The registry's own mark that it should not be used any more.
    pub deprecated: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Downloads {
    pub count: u64,
    pub period: Period,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Month,
    NinetyDays,
    /// Since the beginning; the registry gives nothing newer.
    Ever,
}

impl Downloads {
    /// To compare them; a total says nothing about today.
    pub fn a_month(self) -> u64 {
        match self.period {
            Period::Month => self.count,
            Period::NinetyDays => self.count / 3,
            Period::Ever => 0,
        }
    }
}

/// Lets tests answer in the registries' place.
pub trait Web: Sync {
    /// `None` when there is no such page.
    fn get(&self, url: &str) -> Result<Option<Value>, String>;
}

pub struct Http {
    agent: ureq::Agent,
    last_crates: Mutex<Option<Instant>>,
}

impl Default for Http {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(2)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(25)))
            .user_agent(concat!(
                "revivable/",
                env!("CARGO_PKG_VERSION"),
                " (",
                env!("CARGO_PKG_REPOSITORY"),
                ")"
            ))
            .build();
        Self {
            agent: config.into(),
            last_crates: Mutex::new(None),
        }
    }
}

impl Web for Http {
    fn get(&self, url: &str) -> Result<Option<Value>, String> {
        if url.starts_with("https://crates.io/") {
            let mut last = self.last_crates.lock().map_err(|e| e.to_string())?;
            if let Some(last) = *last {
                std::thread::sleep(CRATES_PAUSE.saturating_sub(last.elapsed()));
            }
            *last = Some(Instant::now());
        }
        let response = self.agent.get(url).call().map_err(|e| e.to_string())?;
        match response.status().as_u16() {
            200 => {}
            404 => return Ok(None),
            status => return Err(format!("status {status}")),
        }
        let mut body = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_BODY)
            .read_to_end(&mut body)
            .map_err(|e| e.to_string())?;
        serde_json::from_slice(&body)
            .map(Some)
            .map_err(|e| e.to_string())
    }
}

/// A package, and the GitHub repositories its registry page names as its home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub usage: Usage,
    pub homes: Vec<Name>,
}

/// `None` when the registry has no such package.
pub fn look_up(web: &dyn Web, package: &Package) -> Result<Option<Found>, String> {
    let name = &package.name;
    let number = |value: &Value, period| value.as_u64().map(|count| Downloads { count, period });
    let text = |value: &Value| value.as_str().unwrap_or("").to_string();
    let (downloads, deprecated, home) = match package.registry {
        Registry::Npm => {
            let id = name.replace('/', "%2f");
            let Some(page) = web.get(&format!("https://registry.npmjs.org/{id}/latest"))? else {
                return Ok(None);
            };
            let repository = &page["repository"];
            let home = format!(
                "{} {}",
                text(repository).replace("github:", "https://github.com/"),
                text(&repository["url"])
            );
            let count = web.get(&format!(
                "https://api.npmjs.org/downloads/point/last-month/{name}"
            ));
            let count = count.ok().flatten().unwrap_or(Value::Null);
            (
                number(&count["downloads"], Period::Month),
                page["deprecated"].as_str().map(str::to_string),
                short_home(&home),
            )
        }
        Registry::Crates => {
            let Some(page) = web.get(&format!("https://crates.io/api/v1/crates/{name}"))? else {
                return Ok(None);
            };
            let page = &page["crate"];
            (
                number(&page["recent_downloads"], Period::NinetyDays),
                None,
                text(&page["repository"]),
            )
        }
        Registry::PyPi => {
            let Some(page) = web.get(&format!("https://pypi.org/pypi/{name}/json"))? else {
                return Ok(None);
            };
            let info = &page["info"];
            let urls = info["project_urls"].as_object();
            let mut home: String = urls
                .into_iter()
                .flat_map(|urls| urls.values())
                .chain([&info["home_page"]])
                .map(|url| text(url) + " ")
                .collect();
            // Many old packages only link their code from the description.
            if links(&home).is_empty() {
                home = text(&info["description"]);
            }
            let is_inactive = info["classifiers"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|c| c == "Development Status :: 7 - Inactive");
            let count = web.get(&format!(
                "https://pypistats.org/api/packages/{}/recent",
                name.to_lowercase()
            ));
            let count = count.ok().flatten().unwrap_or(Value::Null);
            (
                number(&count["data"]["last_month"], Period::Month),
                is_inactive.then(|| "marked as inactive".to_string()),
                home,
            )
        }
        Registry::Packagist => {
            let page = web.get(&format!(
                "https://packagist.org/packages/{}.json",
                name.to_lowercase()
            ))?;
            let Some(page) = page else {
                return Ok(None);
            };
            let page = &page["package"];
            let abandoned = match &page["abandoned"] {
                Value::String(next) if !next.is_empty() => {
                    Some(format!("marked as abandoned, use {next}"))
                }
                Value::Null | Value::Bool(false) => None,
                _ => Some("marked as abandoned".into()),
            };
            (
                number(&page["downloads"]["monthly"], Period::Month),
                abandoned,
                text(&page["repository"]),
            )
        }
        Registry::RubyGems => {
            let Some(page) = web.get(&format!("https://rubygems.org/api/v1/gems/{name}.json"))?
            else {
                return Ok(None);
            };
            let home = format!(
                "{} {}",
                text(&page["source_code_uri"]),
                text(&page["homepage_uri"])
            );
            (number(&page["downloads"], Period::Ever), None, home)
        }
    };
    Ok(Some(Found {
        usage: Usage {
            package: package.clone(),
            downloads,
            deprecated,
        },
        homes: links(&home),
    }))
}

/// npm also allows `owner/name` alone and `git@github.com:owner/name`.
fn short_home(text: &str) -> String {
    let text = text
        .trim()
        .replace("git@github.com:", "https://github.com/");
    match Name::parse(&text) {
        Ok(name) => format!("https://github.com/{name}"),
        Err(_) => text,
    }
}

/// The first of a project's packages whose registry page names the project as
/// its home, so that a stranger's package with the same name does not count.
pub fn usage(web: &dyn Web, packages: &[Package], project: &Name) -> Option<Usage> {
    packages.iter().find_map(|package| {
        let found = look_up(web, package).ok()??;
        found.homes.contains(project).then_some(found.usage)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Pages(Vec<(&'static str, Value)>);

    impl Web for Pages {
        fn get(&self, url: &str) -> Result<Option<Value>, String> {
            let page = self.0.iter().find(|(address, _)| *address == url);
            Ok(page.map(|(_, page)| page.clone()))
        }
    }

    fn package(registry: Registry, name: &str) -> Package {
        Package::new(registry, name).unwrap()
    }

    #[test]
    fn only_names_go_into_an_address() {
        use Registry::*;
        for (registry, name) in [
            (Npm, "@babel/core"),
            (Npm, "left-pad"),
            (PyPi, "zope.interface"),
            (Packagist, "a/b"),
        ] {
            assert!(Package::new(registry, name).is_some(), "{name}");
        }
        for (registry, name) in [
            (Npm, "a/b"),
            (Npm, "@a"),
            (Npm, "a?b"),
            (Npm, ""),
            (Crates, "../x"),
            (PyPi, "a b"),
            (PyPi, "a#b"),
            (Packagist, "a"),
            (Packagist, "a/.."),
            (RubyGems, "a%2f"),
        ] {
            assert_eq!(Package::new(registry, name), None, "{name}");
        }
    }

    /// Cut from the real answers of 2026-12-23.
    #[test]
    fn reads_each_registry() {
        let web = Pages(vec![
            (
                "https://registry.npmjs.org/request/latest",
                json!({
                "repository": { "type": "git", "url": "git+https://github.com/request/request.git" },
                "deprecated": "request has been deprecated" }),
            ),
            (
                "https://api.npmjs.org/downloads/point/last-month/request",
                json!({ "downloads": 58_392_992 }),
            ),
            (
                "https://crates.io/api/v1/crates/failure",
                json!({ "crate": {
                "recent_downloads": 5_860_071, "repository": "https://github.com/rust-lang-nursery/failure" } }),
            ),
            (
                "https://pypi.org/pypi/pipreqs/json",
                json!({ "info": { "project_urls": null,
                "home_page": null, "description": "https://github.com/bndr/pipreqs", "classifiers": [] } }),
            ),
            (
                "https://pypistats.org/api/packages/pipreqs/recent",
                json!({ "data": { "last_month": 570_120 } }),
            ),
            (
                "https://packagist.org/packages/swiftmailer/swiftmailer.json",
                json!({ "package": {
                "repository": "https://github.com/swiftmailer/swiftmailer",
                "abandoned": "symfony/mailer", "downloads": { "monthly": 2_253_469 } } }),
            ),
            (
                "https://rubygems.org/api/v1/gems/paperclip.json",
                json!({ "downloads": 82_266_953,
                "source_code_uri": null, "homepage_uri": "https://github.com/thoughtbot/paperclip" }),
            ),
        ]);
        for (registry, name, home, a_month, deprecated) in [
            (
                Registry::Npm,
                "request",
                "request/request",
                58_392_992,
                true,
            ),
            (
                Registry::Crates,
                "failure",
                "rust-lang-nursery/failure",
                1_953_357,
                false,
            ),
            (Registry::PyPi, "pipreqs", "bndr/pipreqs", 570_120, false),
            (
                Registry::Packagist,
                "swiftmailer/swiftmailer",
                "swiftmailer/swiftmailer",
                2_253_469,
                true,
            ),
            (
                Registry::RubyGems,
                "paperclip",
                "thoughtbot/paperclip",
                0,
                false,
            ),
        ] {
            let found = look_up(&web, &package(registry, name)).unwrap().unwrap();
            assert_eq!(found.homes, [Name::parse(home).unwrap()], "{name}");
            assert_eq!(found.usage.downloads.unwrap().a_month(), a_month, "{name}");
            assert_eq!(found.usage.deprecated.is_some(), deprecated, "{name}");
        }
        let request = [
            package(Registry::Npm, "gone"),
            package(Registry::Npm, "request"),
        ];
        assert!(usage(&web, &request, &Name::parse("Request/request").unwrap()).is_some());
        assert_eq!(
            usage(&web, &request, &Name::parse("someone/request").unwrap()),
            None
        );
    }

    #[test]
    fn other_ways_to_name_a_home() {
        for text in [
            "a/b",
            "git@github.com:a/b.git",
            "https://github.com/a/b/tree/main/x",
        ] {
            assert_eq!(
                links(&short_home(text)),
                [Name::parse("a/b").unwrap()],
                "{text}"
            );
        }
    }
}
