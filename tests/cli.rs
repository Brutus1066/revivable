//! The command itself, without a network.

use std::process::{Command, Output};

/// No token, and no `gh` to ask for one.
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_revivable"))
        .args(args)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env("PATH", "")
        .output()
        .unwrap()
}

#[test]
fn wrong_usage() {
    for args in [
        &[][..],
        &["check"],
        &["check", "tool"],
        &["check", "https://gitlab.com/a/b"],
        &["check", "a/b", "--json", "--markdown"],
        &["search", "--limit", "0"],
        &["search", "--limit", "101"],
        &["search", "--quiet-years", "0"],
        &["find", "gardening"],
        &["find", "games", "--surprise"],
        &["search", "word", "--raw", "topic:cli"],
        &["check", "a/b", "--json", "--table"],
        &["brief"],
        &["wanted", "--limit", "0"],
        &["stars", "--quiet-years", "0"],
        &["find", "osint", "--active", "--quiet-years", "2"],
        &["find", "--limit", "0"],
    ] {
        assert_eq!(run(args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn says_how_to_log_in() {
    for args in [
        &["check", "a/b"][..],
        &["search"],
        &["find", "osint"],
        &["wanted"],
        &["stars"],
        &["deps"],
        &["mcp"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("gh auth login"), "{error}");
    }
}
