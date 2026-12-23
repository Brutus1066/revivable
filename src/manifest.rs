//! Package files: the package a project publishes, and the packages it needs.

use crate::name::{Name, links};
use crate::registry::{Package, Registry};
use serde_json::Value as Json;
use std::path::Path;
use toml::Table;

/// The files that name a project's own package.
pub const OWN: [&str; 6] = [
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "setup.cfg",
    "setup.py",
    "composer.json",
];

/// The packages a project publishes, going by its own files.
pub fn own_packages(file: &str, text: &str) -> Option<Package> {
    let from_toml = |path: &[&str]| -> Option<String> {
        let table: Table = text.parse().ok()?;
        let (last, tables) = path.split_last()?;
        let mut table = &table;
        for name in tables {
            table = table.get(*name)?.as_table()?;
        }
        Some(table.get(*last)?.as_str()?.to_string())
    };
    let from_json = || -> Option<Json> {
        let json: Json = serde_json::from_str(text).ok()?;
        (json["private"] != true).then(|| json["name"].clone())
    };
    let (registry, name) = match file {
        "package.json" => (Registry::Npm, from_json()?.as_str()?.to_string()),
        "composer.json" => (Registry::Packagist, from_json()?.as_str()?.to_string()),
        "Cargo.toml" => (Registry::Crates, from_toml(&["package", "name"])?),
        "pyproject.toml" => {
            let name = from_toml(&["project", "name"]);
            let name = name.or_else(|| from_toml(&["tool", "poetry", "name"]))?;
            (Registry::PyPi, name)
        }
        "setup.py" | "setup.cfg" => (Registry::PyPi, assigned_name(text)?),
        _ => return None,
    };
    Package::new(registry, &name)
}

/// `name = "x"` in setup.py, `name = x` in setup.cfg.
fn assigned_name(text: &str) -> Option<String> {
    for (at, _) in text.match_indices("name") {
        let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if text[..at].ends_with(is_word) {
            continue;
        }
        let Some(value) = text[at + 4..].trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start_matches([' ', '\t', '"', '\'']);
        let end = value.find(|c: char| !is_word(c) && c != '-' && c != '.');
        let name = &value[..end.unwrap_or(value.len())];
        if !name.is_empty() {
            return Some(name.into());
        }
    }
    None
}

/// Something a project needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    Package(Package),
    /// Go names the repository itself.
    Repository(Name),
}

impl Need {
    pub fn label(&self) -> String {
        match self {
            Self::Package(p) => format!("{} {}", p.registry.name(), p.name),
            Self::Repository(name) => format!("Go {name}"),
        }
    }
}

/// What the package files in a folder ask for: only the direct needs, which
/// are the ones you can replace. Also the files that were read.
pub fn needs(folder: &Path) -> Result<(Vec<Need>, Vec<String>), String> {
    let mut found: Vec<Need> = Vec::new();
    let mut files = Vec::new();
    for file in [
        "package.json",
        "Cargo.toml",
        "pyproject.toml",
        "requirements.txt",
        "composer.json",
        "Gemfile",
        "go.mod",
    ] {
        let path = folder.join(file);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("could not read {}: {e}", path.display())),
        };
        let needs = needs_in(file, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        for need in needs {
            if !found.contains(&need) {
                found.push(need);
            }
        }
        files.push(file.to_string());
    }
    Ok((found, files))
}

fn needs_in(file: &str, text: &str) -> Result<Vec<Need>, String> {
    let package = |registry, name: &str| Package::new(registry, name).map(Need::Package);
    let text = text.trim_start_matches('\u{feff}');
    Ok(match file {
        "package.json" | "composer.json" => {
            let json: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
            let (registry, lists): (_, &[&str]) = if file == "package.json" {
                let lists = &["dependencies", "devDependencies", "optionalDependencies"];
                (Registry::Npm, lists)
            } else {
                (Registry::Packagist, &["require", "require-dev"])
            };
            lists
                .iter()
                .filter_map(|list| json[*list].as_object())
                .flatten()
                // A folder or address, not a package from the registry.
                .filter(|(_, version)| {
                    let version = version.as_str().unwrap_or("");
                    !version.contains([':', '/']) || version.starts_with("npm:")
                })
                .filter_map(|(name, version)| {
                    let alias = version.as_str().and_then(|v| v.strip_prefix("npm:"));
                    let alias =
                        alias.map(|v| v.rfind('@').filter(|at| *at > 0).map_or(v, |at| &v[..at]));
                    package(registry, alias.unwrap_or(name))
                })
                .collect()
        }
        "Cargo.toml" => {
            let table: Table = text
                .parse()
                .map_err(|e: toml::de::Error| e.message().to_string())?;
            let mut needs = Vec::new();
            cargo_needs(&table, &mut needs);
            for part in ["workspace", "target"] {
                if let Some(part_table) = table.get(part).and_then(|t| t.as_table()) {
                    cargo_needs(part_table, &mut needs);
                    if part == "target" {
                        for target in part_table.values().filter_map(|t| t.as_table()) {
                            cargo_needs(target, &mut needs);
                        }
                    }
                }
            }
            needs
        }
        "pyproject.toml" => {
            let table: Table = text
                .parse()
                .map_err(|e: toml::de::Error| e.message().to_string())?;
            let project = table.get("project").and_then(|t| t.as_table());
            let list = |value: Option<&toml::Value>| -> Vec<String> {
                let items = value.and_then(|v| v.as_array()).into_iter().flatten();
                items
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            };
            let mut lines = list(project.and_then(|p| p.get("dependencies")));
            let optional = project.and_then(|p| p.get("optional-dependencies"));
            for extra in optional
                .and_then(|t| t.as_table())
                .into_iter()
                .flat_map(|t| t.values())
            {
                lines.extend(list(Some(extra)));
            }
            let poetry = table.get("tool").and_then(|t| t.get("poetry"));
            let poetry = poetry
                .and_then(|t| t.get("dependencies"))
                .and_then(|t| t.as_table());
            let names = poetry
                .into_iter()
                .flat_map(|t| t.keys())
                .filter(|name| *name != "python");
            lines.extend(names.cloned());
            lines.iter().filter_map(|line| python_name(line)).collect()
        }
        "requirements.txt" => text.lines().filter_map(python_name).collect(),
        "Gemfile" => text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("gem "))
            .filter(|rest| {
                !["path:", "git:", "github:", ":path", ":git", ":github"]
                    .iter()
                    .any(|w| rest.contains(w))
            })
            .filter_map(|rest| {
                let rest = rest.trim_start();
                let quote = rest.chars().next().filter(|c| "\"'".contains(*c))?;
                package(Registry::RubyGems, rest[1..].split(quote).next()?)
            })
            .collect(),
        "go.mod" => text
            .lines()
            .filter(|line| !line.contains("// indirect") && !line.trim().starts_with("module"))
            .flat_map(links)
            .map(Need::Repository)
            .collect(),
        _ => Vec::new(),
    })
}

fn cargo_needs(table: &Table, needs: &mut Vec<Need>) {
    for list in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let list = table.get(list).and_then(|t| t.as_table());
        for (name, value) in list.into_iter().flatten() {
            let has = |key: &str| value.get(key).is_some();
            // From a folder, another repository, or named in the workspace.
            if has("path") || has("git") || has("workspace") {
                continue;
            }
            let real = value.get("package").and_then(|p| p.as_str());
            let package = Package::new(Registry::Crates, real.unwrap_or(name));
            needs.extend(package.map(Need::Package));
        }
    }
}

/// `Django[bcrypt]>=4.2 ; python_version > "3"` is `Django`.
fn python_name(line: &str) -> Option<Need> {
    let line = line.trim();
    if line.starts_with(['#', '-']) || line.contains("://") {
        return None;
    }
    let end = line.find(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)));
    let name = &line[..end.unwrap_or(line.len())];
    Package::new(Registry::PyPi, name).map(Need::Package)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_names() {
        for (file, text, name) in [
            ("package.json", r#"{"name":"@a/b"}"#, Some("@a/b")),
            ("package.json", r#"{"name":"site","private":true}"#, None),
            ("package.json", "not json", None),
            (
                "Cargo.toml",
                "[package]\nname = \"x\"\nversion.workspace = true",
                Some("x"),
            ),
            ("Cargo.toml", "[workspace]\nmembers = [\"a\"]", None),
            ("pyproject.toml", "[tool.poetry]\nname = \"p\"", Some("p")),
            (
                "setup.py",
                "filename = 'no'\nsetup(\n    name = 'pipreqs',",
                Some("pipreqs"),
            ),
            ("setup.py", "NAME = 'x'\nsetup(name=NAME)", Some("NAME")),
            (
                "setup.cfg",
                "[metadata]\nname = tool\nversion = 1",
                Some("tool"),
            ),
            ("composer.json", r#"{"name":"a/b"}"#, Some("a/b")),
        ] {
            let found = own_packages(file, text).map(|p| p.name);
            assert_eq!(found.as_deref(), name, "{file} {text}");
        }
    }

    fn labels(file: &str, text: &str) -> Vec<String> {
        needs_in(file, text)
            .unwrap()
            .iter()
            .map(Need::label)
            .collect()
    }

    #[test]
    fn what_a_folder_needs() {
        assert_eq!(
            labels(
                "package.json",
                r#"{"dependencies":{"request":"^2","mine":"file:../mine","c":"npm:@x/chalk@4",
                "g":"github:a/b"},"devDependencies":{"mocha":"*"}}"#
            ),
            ["npm @x/chalk", "npm request", "npm mocha"]
        );
        assert_eq!(
            labels(
                "Cargo.toml",
                "[dependencies]\nserde = \"1\"\nlocal = { path = \"x\" }\n\
                other = { version = \"1\", package = \"real\" }\nw = { workspace = true }\n\
                [target.'cfg(windows)'.dependencies]\nwinapi = \"0.3\"\n[workspace.dependencies]\nlog = \"0.4\""
            ),
            [
                "crates.io real",
                "crates.io serde",
                "crates.io log",
                "crates.io winapi"
            ]
        );
        assert_eq!(
            labels(
                "requirements.txt",
                "# x\n-r other.txt\nDjango[bcrypt]>=4.2 ; python_version > \"3\"\n\
                nose\n\ngit+https://github.com/a/b\n"
            ),
            ["PyPI Django", "PyPI nose"]
        );
        assert_eq!(
            labels(
                "pyproject.toml",
                "[project]\ndependencies = [\"requests>=2\"]\n\
                [tool.poetry.dependencies]\npython = \"^3\"\nflask = \"*\""
            ),
            ["PyPI requests", "PyPI flask"]
        );
        assert_eq!(
            labels(
                "go.mod",
                "module github.com/me/x\n\nrequire (\n\tgithub.com/a/b v1.0.0\n\t\
                github.com/a/big/v2 v2.0.0\n\tgithub.com/c/d v1 // indirect\n\tgolang.org/x/net v0\n)"
            ),
            ["Go a/b", "Go a/big"]
        );
        assert_eq!(
            labels(
                "Gemfile",
                "source 'https://rubygems.org'\ngem 'paperclip', '~> 6'\n  gem \"rails\"\ngem 'l', path: 'x'"
            ),
            ["RubyGems paperclip", "RubyGems rails"]
        );
        assert!(needs_in("package.json", "{").is_err());
    }
}
