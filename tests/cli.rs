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
        &["stars"],
        &["deps"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("gh auth login"), "{error}");
    }
}

#[test]
fn a_list_from_a_file_needs_no_login() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("list.json");
    let path = file.to_str().unwrap();
    let missing = run(&["wanted", "--saved", path]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("list.json"));
    std::fs::write(&file, r#"{"made":"2026-12-21","projects":[]}"#).unwrap();
    let empty = run(&["wanted", "--saved", path]);
    assert_eq!(empty.status.code(), Some(0));
    let text = String::from_utf8(empty.stdout).unwrap();
    assert!(text.contains("From the list of 2026-12-21"), "{text}");
}

#[test]
fn your_own_kinds_come_from_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("kinds.toml");
    let with_file = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_revivable"))
            .args(args)
            .env("REVIVABLE_KINDS", &file)
            .env("GH_TOKEN", "")
            .env("GITHUB_TOKEN", "")
            .env("PATH", "")
            .output()
            .unwrap()
    };
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    let none = text(with_file(&["kinds"]).stdout);
    assert!(
        none.contains("trackers: ") && none.contains("make "),
        "{none}"
    );

    std::fs::write(&file, "[irc]\ntopics = [\"irc-bot\"]\n").unwrap();
    let mine = text(with_file(&["kinds"]).stdout);
    assert!(
        mine.contains("irc: your own (50 stars or more)\n  topics  irc-bot"),
        "{mine}"
    );
    assert!(text(with_file(&["find", "--help"]).stdout).contains("your own"));
    // Known, so the only thing missing is the login.
    assert!(text(with_file(&["find", "irc"]).stderr).contains("gh auth login"));

    std::fs::write(&file, "[irc]\ntopisc = []\n").unwrap();
    for args in [&["kinds"][..], &["find"], &["find", "irc"], &["mcp"]] {
        let output = with_file(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let error = text(output.stderr);
        assert!(
            error.contains("kinds.toml") && error.contains("topisc"),
            "{error}"
        );
    }
    // What does not need it still works.
    assert_eq!(with_file(&["check", "--help"]).status.code(), Some(0));
}
