//! GitHub's GraphQL API, and the token it needs.

use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const MAX_BODY: u64 = 64 * 1024 * 1024;

pub struct Answer {
    pub data: Value,
    /// Something other than a missing repository went wrong, so gaps in the
    /// data prove nothing.
    pub problem: Option<String>,
}

/// Lets tests answer in GitHub's place.
pub trait Graph: Sync {
    fn ask(&self, query: &str) -> Result<Answer, String>;
}

pub struct Api {
    agent: ureq::Agent,
    token: String,
}

impl Api {
    pub fn new(token: String) -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_global(Some(Duration::from_secs(90)))
            .user_agent(concat!("revivable/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: config.into(),
            token,
        }
    }
}

impl Graph for Api {
    fn ask(&self, query: &str) -> Result<Answer, String> {
        let response = self
            .agent
            .post("https://api.github.com/graphql")
            .header("Authorization", format!("Bearer {}", self.token))
            .send_json(json!({ "query": query }))
            .map_err(|e| format!("could not reach GitHub: {e}"))?;
        let status = response.status().as_u16();
        let mut body = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_BODY)
            .read_to_end(&mut body)
            .map_err(|e| format!("GitHub's answer was cut off: {e}"))?;
        read(status, &body)
    }
}

pub fn read(status: u16, body: &[u8]) -> Result<Answer, String> {
    match status {
        200 => {}
        401 => return Err("GitHub rejected the token".into()),
        403 | 429 => return Err("GitHub is limiting requests; wait a few minutes".into()),
        502 | 504 => return Err("GitHub took too long to answer; try a smaller --limit".into()),
        _ => return Err(format!("GitHub answered with status {status}")),
    }
    let mut answer: Value =
        serde_json::from_slice(body).map_err(|e| format!("GitHub's answer made no sense: {e}"))?;
    let problem = answer["errors"].as_array().and_then(|errors| {
        let error = errors.iter().find(|error| error["type"] != "NOT_FOUND")?;
        if error["type"] == "RATE_LIMITED" {
            return Some("the hourly request limit is used up".to_string());
        }
        Some(error["message"].as_str().unwrap_or("unknown error").into())
    });
    let data = answer["data"].take();
    if !data.is_object() {
        let why = problem.unwrap_or_else(|| "no data".into());
        return Err(format!("GitHub could not answer: {why}"));
    }
    Ok(Answer { data, problem })
}

/// From GH_TOKEN, GITHUB_TOKEN, or a logged-in `gh`.
pub fn token() -> Result<String, String> {
    let from_env = ["GH_TOKEN", "GITHUB_TOKEN"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .map(|token| token.trim().to_string())
        .find(|token| !token.is_empty());
    from_env.or_else(from_gh).ok_or_else(|| {
        "this needs a GitHub login: run gh auth login (https://cli.github.com), or set GH_TOKEN \
         to a token; one without any permissions is enough"
            .into()
    })
}

fn from_gh() -> Option<String> {
    let here = std::env::current_dir().ok();
    let gh = find_gh(std::env::var_os("PATH").as_deref(), here.as_deref())?;
    let output = Command::new(&gh)
        .args(["auth", "token", "--hostname", "github.com"])
        .current_dir(gh.parent()?)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let token = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && !token.is_empty()).then_some(token)
}

/// Never a `gh` from the current folder or a relative PATH entry.
fn find_gh(path: Option<&OsStr>, here: Option<&Path>) -> Option<PathBuf> {
    let here = here.and_then(|dir| dir.canonicalize().ok());
    std::env::split_paths(path?)
        .filter(|dir| dir.is_absolute())
        .filter(|dir| dir.canonicalize().is_ok_and(|dir| Some(dir) != here))
        .map(|dir| dir.join(if cfg!(windows) { "gh.exe" } else { "gh" }))
        .find(|gh| gh.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_repository_is_not_a_problem() {
        let body = br#"{"data":{"a":null},"errors":[{"type":"NOT_FOUND","message":"x"}]}"#;
        assert_eq!(read(200, body).unwrap().problem, None);
        let body = br#"{"data":{"a":null},"errors":[{"type":"NOT_FOUND"},{"message":"timeout"}]}"#;
        assert_eq!(read(200, body).unwrap().problem.as_deref(), Some("timeout"));
        let body = br#"{"errors":[{"type":"RATE_LIMITED","message":"x"}]}"#;
        assert!(read(200, body).is_err_and(|e| e.contains("hourly")));
        for (status, body) in [
            (200, &b"<html>"[..]),
            (200, b"{}"),
            (401, b"{}"),
            (502, b""),
        ] {
            assert!(read(status, body).is_err());
        }
    }

    #[test]
    fn never_picks_a_planted_gh() {
        let dir = tempfile::tempdir().unwrap();
        let (here, programs) = (dir.path().join("here"), dir.path().join("programs"));
        for folder in [&here, &programs] {
            std::fs::create_dir(folder).unwrap();
            let gh = if cfg!(windows) { "gh.exe" } else { "gh" };
            std::fs::write(folder.join(gh), "").unwrap();
        }
        let path = std::env::join_paths([Path::new("."), &here, &programs]).unwrap();
        let found = find_gh(Some(&path), Some(&here)).unwrap();
        assert_eq!(found.parent(), Some(programs.as_path()));
    }
}
