//! GitHub's GraphQL API, and the token it needs.

use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};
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

pub const HOW_TO_LOG_IN: &str = "this needs a GitHub login: run gh auth login \
    (https://cli.github.com), or set GH_TOKEN to a token; one without any permissions is enough. \
    Without one, revivable wanted shows the list made every Monday";

/// Stands in for GitHub when there is no login.
pub struct NoLogin;

impl Graph for NoLogin {
    fn ask(&self, _: &str) -> Result<Answer, String> {
        Err(HOW_TO_LOG_IN.into())
    }
}

pub struct Api {
    agent: ureq::Agent,
    token: String,
    /// How many more requests may run at the same time.
    free: Mutex<usize>,
    freed: Condvar,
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
            free: Mutex::new(AT_ONCE),
            freed: Condvar::new(),
        }
    }
}

/// GitHub's GraphQL API often fails once under load and then answers. Only
/// reads are sent, so asking again is safe.
const WAITS: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(6)];
/// More than this at the same time, and GitHub starts to refuse them.
const AT_ONCE: usize = 6;
/// The longest pause GitHub may ask for before it counts as an error.
const LONGEST_PAUSE: u64 = 90;

impl Graph for Api {
    fn ask(&self, query: &str) -> Result<Answer, String> {
        let mut waits = WAITS.iter();
        let mut pauses = 3;
        loop {
            let (status, pause, body) = match self.send_in_turn(query) {
                Ok(reply) => reply,
                Err(e) => match waits.next() {
                    Some(wait) => {
                        std::thread::sleep(*wait);
                        continue;
                    }
                    None => return Err(e),
                },
            };
            if let Some(pause) = pause.filter(|_| pauses > 0) {
                pauses -= 1;
                std::thread::sleep(pause);
                continue;
            }
            let answer = read(status, &body);
            if is_busy(status, &answer)
                && let Some(wait) = waits.next()
            {
                std::thread::sleep(*wait);
                continue;
            }
            return answer;
        }
    }
}

impl Api {
    fn send_in_turn(&self, query: &str) -> Result<Reply, String> {
        let is_full = |free: &mut usize| *free == 0;
        let free = self.free.lock().map_err(|e| e.to_string())?;
        let mut free = self
            .freed
            .wait_while(free, is_full)
            .map_err(|e| e.to_string())?;
        *free -= 1;
        drop(free);
        let reply = self.send(query);
        *self.free.lock().map_err(|e| e.to_string())? += 1;
        self.freed.notify_one();
        reply
    }

    fn send(&self, query: &str) -> Result<Reply, String> {
        let response = self
            .agent
            .post("https://api.github.com/graphql")
            .header("Authorization", format!("Bearer {}", self.token))
            .send_json(json!({ "query": query }))
            .map_err(|e| format!("could not reach GitHub: {e}"))?;
        let status = response.status().as_u16();
        let header = |name: &str| response.headers().get(name)?.to_str().ok();
        let pause = pause(
            status,
            header("retry-after"),
            header("x-ratelimit-remaining"),
        );
        let mut body = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_BODY)
            .read_to_end(&mut body)
            .map_err(|e| format!("GitHub's answer was cut off: {e}"))?;
        Ok((status, pause, body))
    }
}

/// The status, how long GitHub wants us to wait first, and the body.
type Reply = (u16, Option<Duration>, Vec<u8>);

/// How long to wait when too many requests came at once. Nothing helps when
/// the hour's requests are used up.
fn pause(status: u16, retry_after: Option<&str>, remaining: Option<&str>) -> Option<Duration> {
    if !matches!(status, 403 | 429) || remaining == Some("0") {
        return None;
    }
    // Without a number, GitHub asks for a minute.
    let seconds = retry_after.map_or(Some(60), |text| text.trim().parse().ok())?;
    (seconds <= LONGEST_PAUSE).then(|| Duration::from_secs(seconds))
}

/// A failure that asking again may cure: a gateway error, or GitHub giving up
/// on part of the query in time.
fn is_busy(status: u16, answer: &Result<Answer, String>) -> bool {
    let timed_out = |text: &str| text.to_lowercase().contains("timeout");
    matches!(status, 502..=504)
        || match answer {
            Ok(answer) => answer.problem.as_deref().is_some_and(timed_out),
            Err(e) => timed_out(e),
        }
}

pub fn read(status: u16, body: &[u8]) -> Result<Answer, String> {
    match status {
        200 => {}
        401 => return Err("GitHub rejected the token".into()),
        403 | 429 => return Err("GitHub is limiting requests; wait a few minutes".into()),
        502..=504 => {
            return Err(
                "GitHub is too busy to answer, even after three tries; try again in a \
                        minute, or search with a smaller --limit"
                    .into(),
            );
        }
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
pub fn token() -> Option<String> {
    let from_env = ["GH_TOKEN", "GITHUB_TOKEN"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .map(|token| token.trim().to_string())
        .find(|token| !token.is_empty());
    from_env.or_else(from_gh)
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
    fn waits_as_long_as_asked() {
        let seconds = |status, after, left| pause(status, after, left).map(|p| p.as_secs());
        assert_eq!(seconds(403, Some("30"), Some("4000")), Some(30));
        assert_eq!(seconds(429, None, None), Some(60));
        assert_eq!(seconds(403, Some("3600"), None), None);
        assert_eq!(seconds(403, Some("30"), Some("0")), None);
        assert_eq!(seconds(200, None, Some("4000")), None);
    }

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
    fn asks_again_only_when_it_may_help() {
        let ok = |body: &[u8]| read(200, body);
        assert!(is_busy(502, &read(502, b"")));
        assert!(is_busy(504, &read(504, b"<html>")));
        let timeout = br#"{"data":{"a":null},"errors":[{"message":"Timeout on validation"}]}"#;
        assert!(is_busy(200, &ok(timeout)));
        assert!(!is_busy(200, &ok(br#"{"data":{"a":1}}"#)));
        assert!(!is_busy(401, &read(401, b"")));
        let missing = br#"{"data":{"a":null},"errors":[{"type":"NOT_FOUND","message":"x"}]}"#;
        assert!(!is_busy(200, &ok(missing)));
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
