//! The kinds of software `find` knows, each as a set of GitHub topics and words, and the
//! kinds that you add yourself in a file.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    pub about: &'static str,
    pub topics: &'static [&'static str],
    /// Searches in names and descriptions. GitHub got topics in 2017, and projects that were
    /// given up before that have none.
    pub words: &'static [&'static str],
    /// Fewest stars, unless someone asks for another number.
    pub min_stars: u64,
}

const USUAL: Kind = Kind {
    name: "",
    about: "",
    topics: &[],
    words: &[],
    min_stars: 50,
};

/// Topics and words that mostly find tools, checked against GitHub in December 2026.
/// Not the topics `gazelle`, `opentracker` and `unit3d`: those are mostly about animals,
/// GPS devices and the Unity game engine.
const KINDS: &[Kind] = &[
    Kind {
        name: "osint",
        about: "open-source intelligence, recon and threat hunting",
        topics: &[
            "osint",
            "reconnaissance",
            "threat-intelligence",
            "subdomain-enumeration",
            "information-gathering",
            "threat-hunting",
            "google-dorks",
            "investigation",
            "geoint",
            "web-archiving",
        ],
        ..USUAL
    },
    Kind {
        name: "business",
        about: "customers, invoices, stock, shops, bookings and staff",
        topics: &[
            "crm",
            "invoice",
            "project-management",
            "point-of-sale",
            "ecommerce",
            "accounting",
            "inventory-management",
            "helpdesk",
            "erp",
            "booking",
            "time-tracking",
            "business-intelligence",
            "email-marketing",
            "hrm",
            "document-management",
            "live-chat",
        ],
        ..USUAL
    },
    Kind {
        name: "privacy",
        about: "encryption, passwords, anonymity and metadata",
        topics: &[
            "privacy",
            "password-manager",
            "encryption",
            "anonymity",
            "metadata",
            "end-to-end-encryption",
            "ad-blocker",
        ],
        ..USUAL
    },
    Kind {
        name: "selfhosted",
        about: "things to run on your own server",
        topics: &[
            "self-hosted",
            "file-sharing",
            "rss-reader",
            "wiki",
            "note-taking",
            "home-automation",
            "backup",
            "media-server",
        ],
        ..USUAL
    },
    Kind {
        name: "developer",
        about: "command-line and programming tools",
        topics: &[
            "developer-tools",
            "command-line-tool",
            "static-analysis",
            "testing-tools",
            "code-generator",
            "api-client",
            "debugger",
            "linter",
        ],
        ..USUAL
    },
    Kind {
        name: "data",
        about: "scraping, documents, maps and charts",
        topics: &[
            "data-visualization",
            "web-scraping",
            "pdf",
            "etl",
            "ocr",
            "gis",
            "spreadsheet",
            "csv",
        ],
        ..USUAL
    },
    Kind {
        name: "ai",
        about: "chatbots, speech, vision and language models",
        topics: &[
            "large-language-models",
            "chatbot",
            "speech-recognition",
            "text-to-speech",
            "computer-vision",
            "recommender-system",
        ],
        ..USUAL
    },
    Kind {
        name: "games",
        about: "engines, emulators, mods and whole games",
        topics: &[
            "game-engine",
            "emulator",
            "game-development",
            "modding",
            "roguelike",
            "minecraft-mod",
        ],
        ..USUAL
    },
    Kind {
        name: "media",
        about: "music, video, pictures and podcasts",
        topics: &[
            "music-player",
            "video-player",
            "podcast",
            "screenshot",
            "photo-gallery",
            "video-editor",
            "image-editor",
            "screen-recorder",
        ],
        ..USUAL
    },
    Kind {
        name: "desktop",
        about: "launchers, editors, file and window managers",
        topics: &[
            "launcher",
            "window-manager",
            "file-manager",
            "text-editor",
            "terminal-emulator",
            "markdown-editor",
            "productivity",
            "calendar",
        ],
        ..USUAL
    },
    Kind {
        name: "learning",
        about: "school, languages, maths and recipes",
        topics: &[
            "education",
            "math",
            "language-learning",
            "flashcards",
            "recipes",
        ],
        ..USUAL
    },
    Kind {
        name: "trackers",
        about: "code for BitTorrent trackers and their websites, old and new",
        topics: &[
            "torrent-tracker",
            "bittorrent-tracker",
            "private-tracker",
            "nexusphp",
        ],
        words: &[
            "torrent tracker",
            "bittorrent tracker",
            "tbdev",
            "torrenttrader",
            "torrentbits",
            "torrentstrike",
            "btitracker",
            "xbtit",
            "xbtt",
            "whatcd",
            "gazelle torrent",
            "nexusphp",
            "torrentpier",
            "peertracker",
            "opentracker torrent",
            "chihaya",
            "unit3d tracker",
            "bittorrent source code",
            "torrent site",
        ],
        min_stars: 1,
    },
    Kind {
        name: "torrents",
        about: "BitTorrent clients, libraries, search and streaming",
        topics: &[
            "torrent-client",
            "bittorrent-client",
            "torrent-search",
            "torrent-downloader",
            "torrent-streaming",
            "webtorrent",
            "qbittorrent",
            "magnet-link",
            "bencode",
            "bittorrent",
        ],
        words: &[
            "torrent client",
            "torrent search",
            "torrent file",
            "magnet link",
            "transmission torrent",
            "libtorrent",
            "dht crawler",
        ],
        min_stars: 20,
    },
    Kind {
        name: "seedbox",
        about: "automation: autodl, RSS, rTorrent and Deluge add-ons, Sonarr and friends",
        topics: &[
            "seedbox",
            "rtorrent",
            "rutorrent",
            "autodl-irssi",
            "cross-seed",
            "flexget",
            "autobrr",
            "sonarr",
            "radarr",
            "jackett",
            "torznab",
            "sabnzbd",
            "nzbget",
        ],
        words: &[
            "autodl irssi",
            "rutorrent plugin",
            "deluge plugin",
            "seedbox script",
            "torrent rss",
            "torrent upload",
            "usenet",
            "nzb",
        ],
        min_stars: 10,
    },
];

/// The built-in kinds, then your own.
pub fn all() -> &'static [Kind] {
    static ALL: OnceLock<Vec<Kind>> = OnceLock::new();
    ALL.get_or_init(|| own().clone().unwrap_or_else(|_| KINDS.to_vec()))
}

/// What is wrong with your file, if anything.
pub fn problem() -> Option<&'static str> {
    own().as_ref().err().map(String::as_str)
}

/// Read once: the kinds do not change while the program runs.
fn own() -> &'static Result<Vec<Kind>, String> {
    static OWN: OnceLock<Result<Vec<Kind>, String>> = OnceLock::new();
    OWN.get_or_init(|| {
        let Some(path) = file() else {
            return Ok(KINDS.to_vec());
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => with_own(&text).map_err(|why| format!("{}: {why}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(KINDS.to_vec()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    })
}

/// Where your own kinds are, whether the file exists or not.
pub fn file() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value: &OsString| !value.is_empty());
    if let Some(path) = set("REVIVABLE_KINDS") {
        return Some(path.into());
    }
    Some(folder()?.join("kinds.toml"))
}

/// Where revivable keeps what is yours.
pub fn folder() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value: &OsString| !value.is_empty());
    let folder = if cfg!(windows) {
        PathBuf::from(set("APPDATA")?)
    } else if let Some(folder) = set("XDG_CONFIG_HOME").filter(|f| Path::new(f).is_absolute()) {
        folder.into()
    } else {
        PathBuf::from(set("HOME")?).join(".config")
    };
    Some(folder.join("revivable"))
}

pub const EXAMPLE: &str = r#"[irc]
about = "chat clients, bots and bouncers"
topics = ["irc", "irc-bot", "irc-client"]
words = ["irc bouncer"]
min_stars = 20
"#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    about: Option<String>,
    #[serde(default)]
    topics: Vec<String>,
    #[serde(default)]
    words: Vec<String>,
    min_stars: Option<u64>,
}

/// More than this would use up GitHub's limit in a few searches.
const MOST: usize = 40;

/// Your kinds behind the built-in ones. One with a built-in name adds to it.
fn with_own(text: &str) -> Result<Vec<Kind>, String> {
    // Windows editors may put a mark in front.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let own: BTreeMap<String, Own> = toml::from_str(text).map_err(|e| e.to_string())?;
    let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let mut kinds = KINDS.to_vec();
    for (name, own) in own {
        let is_name = |text: &str| !text.is_empty() && text.chars().all(is_plain);
        if !is_name(&name) || name.len() > 20 {
            return Err(format!(
                "[{name}]: a name has up to 20 small letters, digits and dashes"
            ));
        }
        if let Some(topic) = own.topics.iter().find(|topic| !is_name(topic)) {
            return Err(format!(
                "[{name}]: \"{topic}\" is no GitHub topic; those have small letters, digits and dashes"
            ));
        }
        if own.words.iter().any(|w| !w.contains(char::is_alphanumeric)) {
            return Err(format!("[{name}]: there are empty words"));
        }
        if own.topics.is_empty() && own.words.is_empty() {
            return Err(format!("[{name}]: give it topics or words"));
        }
        let old = kinds.iter().position(|kind| kind.name == name);
        let base = old.map_or(USUAL, |i| kinds[i]);
        let kind = Kind {
            name: keep(name),
            about: own.about.map_or_else(
                || {
                    if old.is_some() {
                        base.about
                    } else {
                        "your own"
                    }
                },
                |about| keep(crate::report::clean(&about)),
            ),
            topics: joined(base.topics, own.topics),
            words: joined(base.words, own.words),
            min_stars: own.min_stars.unwrap_or(base.min_stars),
        };
        if kind.topics.len() + kind.words.len() > MOST {
            return Err(format!(
                "[{}]: more than {MOST} topics and words",
                kind.name
            ));
        }
        match old {
            Some(i) => kinds[i] = kind,
            None => kinds.push(kind),
        }
    }
    Ok(kinds)
}

/// The kinds live as long as the program, like the built-in ones.
fn keep(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn joined(old: &'static [&'static str], new: Vec<String>) -> &'static [&'static str] {
    let mut all = old.to_vec();
    for text in new {
        let text = text.trim().to_string();
        if !all.contains(&text.as_str()) {
            all.push(keep(text));
        }
    }
    Box::leak(all.into_boxed_slice())
}

pub fn parse(name: &str) -> Result<&'static Kind, String> {
    let name = name.to_ascii_lowercase();
    if let Some(why) = problem() {
        return Err(why.to_string());
    }
    all().iter().find(|kind| kind.name == name).ok_or_else(|| {
        let known: Vec<&str> = all().iter().map(|kind| kind.name).collect();
        format!("the kinds are {}", known.join(", "))
    })
}

/// Whether a project is about these words. GitHub also finds them deep inside descriptions
/// that hold a whole page of popular words, or a text pasted by mistake.
pub fn is_about(words: &str, name: &str, description: &str, topics: &[String]) -> bool {
    let start: String = description.chars().take(160).collect();
    let text = format!("{name} {start} {}", topics.join(" ")).to_lowercase();
    words
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// One from each list in turn, so that a big list does not crowd out the
/// others. Something in several lists comes once.
pub fn mix<T: PartialEq>(lists: Vec<Vec<T>>) -> Vec<T> {
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut mixed: Vec<T> = Vec::new();
    loop {
        let mut is_done = true;
        for list in &mut lists {
            if let Some(next) = list.by_ref().find(|item| !mixed.contains(item)) {
                mixed.push(next);
                is_done = false;
            }
        }
        if is_done {
            return mixed;
        }
    }
}

/// Lists of links, courses and the like: nothing to revive as software.
pub fn is_reading(name: &str, description: &str, topics: &[String]) -> bool {
    const WORDS: &[&str] = &[
        "awesome",
        "cheatsheet",
        "cheatsheets",
        "tutorial",
        "tutorials",
        "course",
        "courses",
        "bootcamp",
        "ebook",
        "ebooks",
        "writeups",
        "roadmap",
        "boilerplate",
    ];
    const PHRASES: &[&str] = &[
        "curated list",
        "collection of links",
        "list of resources",
        "cheat sheet",
        "interview questions",
        "sample project",
        "sample application",
        "demo project",
    ];
    let description = description.to_lowercase();
    // "An awesome tool" is still a tool, so that word only counts in a name.
    let has_word = |text: &str, skip: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| word != skip && WORDS.contains(&word))
    };
    has_word(&name.to_lowercase(), "")
        || has_word(&description, "awesome")
        || PHRASES.iter().any(|phrase| description.contains(phrase))
        || topics
            .iter()
            .any(|topic| topic == "awesome" || topic == "awesome-list")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_fairly() {
        let lists = vec![vec![1, 2, 3, 4], vec![2, 9], vec![], vec![7]];
        assert_eq!(mix(lists), [1, 2, 7, 3, 9, 4]);
        assert!(mix::<u8>(vec![]).is_empty());
    }

    #[test]
    fn kinds_are_valid() {
        for (i, kind) in KINDS.iter().enumerate() {
            assert_eq!(parse(&kind.name.to_uppercase()), Ok(kind));
            assert!(KINDS[..i].iter().all(|other| other.name != kind.name));
            let is_topic = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            assert!(kind.topics.iter().all(|topic| topic.chars().all(is_topic)));
            assert!(!kind.topics.is_empty() && kind.topics.len() + kind.words.len() <= MOST);
            assert!(kind.min_stars > 0 && !kind.about.is_empty());
        }
        assert!(parse("gardening").unwrap_err().contains("business"));
    }

    #[test]
    fn your_own_kinds() {
        let kinds = with_own(&format!("\u{feff}{EXAMPLE}")).unwrap();
        assert_eq!(kinds.len(), KINDS.len() + 1);
        let irc = kinds.last().unwrap();
        assert_eq!(
            (irc.name, irc.words, irc.min_stars),
            ("irc", &["irc bouncer"][..], 20)
        );
        assert_eq!(with_own("").unwrap(), KINDS);

        let kinds =
            with_own("[trackers]\nwords = [\"tsue\", \"tbdev\"]\n[x]\ntopics = [\"irc\"]").unwrap();
        let old = parse("trackers").unwrap();
        let more = kinds.iter().find(|kind| kind.name == "trackers").unwrap();
        assert_eq!(more.words.len(), old.words.len() + 1);
        assert_eq!(
            (more.about, more.topics, more.min_stars),
            (old.about, old.topics, 1)
        );
        assert_eq!(kinds.last().unwrap().min_stars, 50);
    }

    #[test]
    fn says_what_is_wrong_with_your_file() {
        let many: Vec<String> = (0..41).map(|i| format!("\"t{i}\"")).collect();
        for (text, why) in [
            ("[My Kind]\ntopics = [\"irc\"]", "expected"),
            ("[IRC]\ntopics = [\"irc\"]", "small letters"),
            ("[irc]", "topics or words"),
            ("[irc]\ntopics = [\"IRC bots\"]", "IRC bots"),
            ("[irc]\nwords = [\" \"]", "empty"),
            ("[irc]\ntopic = [\"irc\"]", "unknown field"),
            ("[irc]\ntopics = \"irc\"", "sequence"),
            (
                &format!("[irc]\ntopics = [{}]", many.join(",")),
                "more than 40",
            ),
        ] {
            let error = with_own(text).unwrap_err();
            assert!(error.contains(why), "{text}: {error}");
        }
    }

    #[test]
    fn words_must_be_what_it_is_about() {
        let none: &[String] = &[];
        assert!(is_about("whatcd", "WhatCD/Gazelle", "", none));
        assert!(is_about(
            "Torrent tracker",
            "a/b",
            "A private TRACKER for torrents",
            none
        ));
        assert!(is_about(
            "torrent tracker",
            "a/tracker",
            "",
            &["torrent".into()]
        ));
        assert!(!is_about("torrent tracker", "a/torrent", "", none));
        let page = format!("{} torrent tracker", "spam ".repeat(60));
        assert!(!is_about("torrent tracker", "a/b", &page, none));
    }

    #[test]
    fn reading_is_not_software() {
        let none: &[String] = &[];
        assert!(is_reading("awesome-osint", "", none));
        assert!(is_reading("x", "A curated list of things", none));
        assert!(is_reading("x", "Code for my React course.", none));
        assert!(is_reading("x", "", &["awesome-list".to_string()]));
        assert!(!is_reading("crm", "An awesome CRM for resources", none));
    }
}
