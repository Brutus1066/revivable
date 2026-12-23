//! The kinds of software `find` knows, each as a set of GitHub topics.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    pub about: &'static str,
    pub topics: &'static [&'static str],
}

/// Topics that mostly hold tools, checked against GitHub in December 2026.
pub const KINDS: &[Kind] = &[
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
    },
];

pub fn parse(name: &str) -> Result<&'static Kind, String> {
    let name = name.to_ascii_lowercase();
    KINDS.iter().find(|kind| kind.name == name).ok_or_else(|| {
        let known: Vec<&str> = KINDS.iter().map(|kind| kind.name).collect();
        format!("the kinds are {}", known.join(", "))
    })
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
        }
        assert!(parse("gardening").unwrap_err().contains("business"));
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
