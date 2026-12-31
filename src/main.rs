use clap::builder::styling::{AnsiColor, Styles};
use clap::{Args, CommandFactory, Parser, Subcommand};
use ratatui::crossterm::terminal;
use revivable::app;
use revivable::brief::brief;
use revivable::collect::Filter;
use revivable::date::{today, years_before};
use revivable::engine::{Engine, Event, Outcome, Request, Sort, surprise};
use revivable::github::token;
use revivable::kept::Shortlist;
use revivable::kinds::{self, Kind};
use revivable::like::Pulse;
use revivable::mcp;
use revivable::name::Name;
use revivable::registry::Http;
use revivable::report::{self, Item};
use revivable::saved::Place;
use revivable::view;
use serde_json::{Value, json};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const STYLES: Styles = Styles::styled()
    .header(AnsiColor::BrightGreen.on_default().bold())
    .usage(AnsiColor::BrightGreen.on_default().bold())
    .literal(AnsiColor::BrightCyan.on_default())
    .placeholder(AnsiColor::BrightYellow.on_default());

/// Find open-source projects that need a new maintainer: the ones whose owner
/// is asking, and the quiet ones people still use.
#[derive(Parser)]
#[command(
    version,
    styles = STYLES,
    after_help = "Examples:
  revivable                              the full-screen view
  revivable wanted --language rust       owners asking for help
  revivable find games media             quiet projects of some kinds
  revivable find trackers -l php         old BitTorrent tracker code in PHP
  revivable find --surprise              a random corner of GitHub
  revivable check plietar/librespot      everything about one project
  revivable like WhatCD/Gazelle          projects of the same sort
  revivable keep WhatCD/Gazelle          put it on your shortlist
  revivable keep                         the shortlist, and what changed
  revivable brief request/request        a plan for taking it over
  revivable deps .                       which of your dependencies went quiet
  revivable stars                        which of your stars went quiet"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Ask only GitHub, not npm, crates.io, PyPI, Packagist or RubyGems
    #[arg(long, global = true)]
    github_only: bool,
    /// Plain letters instead of stars, bars and arrows
    #[arg(long, global = true)]
    ascii: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Projects whose owner is asking for a maintainer
    Wanted(Wanted),
    /// A mix of quiet projects of some kinds
    #[command(after_help = kinds_help())]
    Find(Find),
    /// The kinds that find knows, what each one searches, and how to add your own
    Kinds,
    /// Quiet projects by words, language and more
    Search(Search),
    /// Look closely at one project or several
    Check {
        /// OWNER/NAME or its github.com address
        #[arg(required = true, num_args = 1..=50, value_parser = Name::parse)]
        repos: Vec<Name>,
        #[command(flatten)]
        output: Output,
    },
    /// Projects that say the same about themselves, dead or alive
    Like {
        /// OWNER/NAME or its github.com address
        #[arg(value_parser = Name::parse)]
        repo: Name,
        /// Such as rust or "c++"
        #[arg(short, long)]
        language: Option<String>,
        /// Only the living ones, or only the quiet ones
        #[arg(long, value_enum, default_value_t)]
        pulse: Pulse,
        /// How many to check
        #[arg(long, value_name = "N", default_value_t = 12,
              value_parser = clap::value_parser!(u32).range(1..=60))]
        limit: u32,
        #[command(flatten)]
        output: Output,
    },
    /// Your shortlist and what changed since; with names, puts them on it
    Keep {
        /// OWNER/NAME or its github.com address
        #[arg(num_args = 0..=50, value_parser = Name::parse)]
        repos: Vec<Name>,
        /// Take them off the list instead
        #[arg(long, requires = "repos")]
        remove: bool,
        #[command(flatten)]
        output: Output,
    },
    /// A plan for taking a project over, in Markdown
    Brief {
        /// OWNER/NAME or its github.com address
        #[arg(value_parser = Name::parse)]
        repo: Name,
    },
    /// Which direct dependencies of a folder went quiet, and who carries them on
    Deps {
        /// Has package.json, Cargo.toml, pyproject.toml, requirements.txt,
        /// composer.json, Gemfile or go.mod
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Exit with 1 when something needs a look, for automatic checks
        #[arg(long)]
        strict: bool,
        /// How many to check
        #[arg(long, value_name = "N", default_value_t = 100,
              value_parser = clap::value_parser!(u32).range(1..=500))]
        limit: u32,
        #[arg(long, value_enum, default_value_t)]
        sort: Sort,
        #[command(flatten)]
        output: Output,
    },
    /// Which starred projects went quiet, and who carries them on
    Stars {
        /// A GitHub user; without one, you
        user: Option<String>,
        /// Nothing pushed for this many years
        #[arg(long, value_name = "N", default_value_t = 2,
              value_parser = clap::value_parser!(u32).range(1..=20))]
        quiet_years: u32,
        /// How many to check
        #[arg(long, value_name = "N", default_value_t = 30,
              value_parser = clap::value_parser!(u32).range(1..=200))]
        limit: u32,
        #[arg(long, value_enum, default_value_t)]
        sort: Sort,
        #[command(flatten)]
        output: Output,
    },
    /// Serve these answers to an AI tool (Model Context Protocol)
    #[command(after_help = "For Claude Code:\n  claude mcp add revivable -- revivable mcp")]
    Mcp,
}

fn kinds_help() -> String {
    let lines: Vec<String> = kinds::all()
        .iter()
        .map(|kind| format!("  {:<11} {}", kind.name, kind.about))
        .collect();
    format!(
        "Kinds:\n{}\n\nrevivable kinds shows what they search, and how to add your own.",
        lines.join("\n")
    )
}

#[derive(Args)]
struct FilterArgs {
    /// Such as rust or "c++"
    #[arg(short, long)]
    language: Option<String>,
    /// GitHub's short name, such as mit or apache-2.0
    #[arg(long, visible_alias = "licence")]
    license: Option<String>,
    /// Fewest stars (search: 100, find: 50, or fewer for kinds with small projects)
    #[arg(long, value_name = "N")]
    min_stars: Option<u64>,
    /// Nothing pushed for this many years (3)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=20))]
    quiet_years: Option<u32>,
    /// Only projects their owner has archived
    #[arg(long)]
    archived: bool,
    /// Largest repository size
    #[arg(long, value_name = "KB")]
    max_size: Option<u64>,
}

impl FilterArgs {
    fn filter(&self, min_stars: u64, is_active: bool) -> Filter {
        let years = if is_active {
            1
        } else {
            self.quiet_years.unwrap_or(3)
        };
        Filter {
            language: self.language.clone(),
            licence: self.license.clone(),
            min_stars: self.min_stars.unwrap_or(min_stars),
            max_size_kb: self.max_size,
            is_archived: self.archived,
            is_active,
            day: years_before(&today(), years),
            ..Filter::default()
        }
    }
}

#[derive(Args)]
struct Wanted {
    /// Such as rust or "c++"
    #[arg(short, long)]
    language: Option<String>,
    /// Fewest stars
    #[arg(long, value_name = "N", default_value_t = 100)]
    min_stars: u64,
    /// How far back an open request may be (2)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=20))]
    years: Option<u32>,
    /// Leave out the first N, as the end of the last list says
    #[arg(long, value_name = "N", default_value_t = 0)]
    skip: u32,
    /// How many to show
    #[arg(long, value_name = "N", default_value_t = 16,
          value_parser = clap::value_parser!(u32).range(1..=500))]
    limit: u32,
    /// What comes first
    #[arg(long, value_enum, default_value = "stars")]
    sort: Sort,
    /// Read the list made every Monday instead of asking GitHub: quick, and
    /// needs no login. Or read a FILE written with --json
    #[arg(long, value_name = "FILE", num_args = 0..=1)]
    saved: Option<Option<PathBuf>>,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
struct Page {
    /// Leave out the first N, to see the next ones
    #[arg(long, value_name = "N", default_value_t = 0,
          value_parser = clap::value_parser!(u32).range(0..=400))]
    skip: u32,
    /// How many to check, up to 100
    #[arg(long, value_name = "N", default_value_t = 16,
          value_parser = clap::value_parser!(u32).range(1..=100))]
    limit: u32,
    /// What comes first
    #[arg(long, value_enum, default_value_t)]
    sort: Sort,
}

#[derive(Args)]
struct Find {
    /// One or more kinds; without any, osint and business
    #[arg(value_name = "KIND", value_parser = kinds::parse)]
    kinds: Vec<&'static Kind>,
    /// Pick the kinds and the place to start at random
    #[arg(long, conflicts_with_all = ["kinds", "skip"])]
    surprise: bool,
    /// Projects that are alive instead, to use or to help
    #[arg(long, conflicts_with_all = ["archived", "quiet_years"])]
    active: bool,
    #[command(flatten)]
    filter: FilterArgs,
    #[command(flatten)]
    page: Page,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
struct Search {
    /// Words in the name, description or README
    words: Vec<String>,
    /// A GitHub topic, such as cli
    #[arg(long)]
    topic: Option<String>,
    /// GitHub's own search language instead of the other filters
    #[arg(long, value_name = "QUERY", conflicts_with_all = [
        "words", "topic", "language", "license", "min_stars", "quiet_years", "archived", "max_size"
    ])]
    raw: Option<String>,
    #[command(flatten)]
    filter: FilterArgs,
    /// How many to check, up to 100
    #[arg(long, value_name = "N", default_value_t = 15,
          value_parser = clap::value_parser!(u32).range(1..=100))]
    limit: u32,
    /// What comes first
    #[arg(long, value_enum, default_value_t)]
    sort: Sort,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
struct Output {
    /// Machine-readable output
    #[arg(long)]
    json: bool,
    /// A report to save or paste
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
    /// The same as a short Markdown table
    #[arg(long, conflicts_with_all = ["json", "markdown"])]
    table: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let has_screen = std::io::stdout().is_terminal();
    view::use_rich_signs(has_screen && !cli.ascii && shows_rich_signs());
    let engine = || {
        token().map_or_else(Engine::without_login, |token| {
            Engine::new(token, !cli.github_only)
        })
    };
    let needs_kinds = matches!(&cli.command, None | Some(Command::Find(_) | Command::Mcp));
    let result = match cli.command {
        // Better than leaving out what someone wrote down.
        _ if needs_kinds && kinds::problem().is_some() => {
            Err(kinds::problem().unwrap_or_default().to_string())
        }
        Some(command) => run(engine(), command),
        // Scripts and pipes get the help.
        None if std::io::stdin().is_terminal() && has_screen => {
            app::run(engine()).map(|()| (String::new(), 0))
        }
        None => {
            let help = Cli::command().render_help();
            let _ = write!(anstream::stderr(), "{}", help.ansi());
            return ExitCode::from(2);
        }
    };
    match result {
        Ok((text, code)) => {
            let mut out = anstream::stdout().lock();
            let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
            ExitCode::from(code)
        }
        Err(text) => {
            let _ = writeln!(anstream::stderr(), "error: {}", report::clean(&text));
            ExitCode::from(2)
        }
    }
}

/// The old Windows console has no font for them, and neither has a Linux
/// console without UTF-8.
fn shows_rich_signs() -> bool {
    let has = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if cfg!(windows) {
        return has("WT_SESSION") || has("TERM_PROGRAM") || has("ALACRITTY_WINDOW_ID");
    }
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    let is_utf8 = |name: String| name.to_lowercase().replace('-', "").contains("utf8");
    locale.is_some_and(is_utf8) && std::env::var("TERM").is_ok_and(|term| term != "linux")
}

type Shown = Result<(String, u8), String>;

fn run(engine: Engine, command: Command) -> Shown {
    let engine = match &command {
        Command::Wanted(Wanted {
            saved: Some(file), ..
        }) => {
            let public = || Place::Public(Box::new(Http::default()));
            engine.with_saved(file.clone().map_or_else(public, Place::File))
        }
        _ => engine,
    };
    let engine = &engine;
    match command {
        Command::Wanted(options) => {
            let request = Request::Wanted {
                filter: Filter {
                    language: options.language,
                    min_stars: options.min_stars,
                    day: engine.asked_since(options.years),
                    ..Filter::default()
                },
                skip: options.skip as usize,
                limit: options.limit as usize,
            };
            list(engine, &request, options.sort, &options.output)
        }
        Command::Kinds => list_kinds(),
        Command::Find(options) => find(engine, &options),
        Command::Search(options) => {
            let words = options.words.join(" ");
            let request = Request::Search {
                filter: Filter {
                    words: Some(words).filter(|words| !words.trim().is_empty()),
                    topic: options.topic,
                    raw: options.raw,
                    ..options.filter.filter(100, false)
                },
                limit: options.limit as usize,
            };
            list(engine, &request, options.sort, &options.output)
        }
        Command::Check { repos, output } => check(engine, repos, &output),
        Command::Like {
            repo,
            language,
            pulse,
            limit,
            output,
        } => {
            let request = Request::Like {
                name: repo,
                language,
                pulse,
                limit: limit as usize,
            };
            list(engine, &request, Sort::Wanted, &output)
        }
        Command::Keep {
            repos,
            remove,
            output,
        } => keep(engine, repos, remove, &output),
        Command::Brief { repo } => {
            let outcome = ask(engine, &Request::Check(vec![repo.clone()]), Sort::Wanted)?;
            let item = outcome.items.first().ok_or_else(|| missing(&repo))?;
            Ok((brief(item), 0))
        }
        Command::Deps {
            folder,
            strict,
            limit,
            sort,
            output,
        } => {
            let limit = limit as usize;
            let outcome = ask(engine, &Request::Deps { folder, limit }, sort)?;
            let code = match (strict, outcome.items.is_empty(), outcome.is_partial) {
                (true, false, _) => 1,
                // Nothing found, but not everything was looked at.
                (true, true, true) => 2,
                _ => 0,
            };
            Ok((show(outcome, &output), code))
        }
        Command::Stars {
            user,
            quiet_years,
            limit,
            sort,
            output,
        } => {
            let request = Request::Stars {
                user,
                day: years_before(engine.today(), quiet_years),
                limit: limit as usize,
            };
            list(engine, &request, sort, &output)
        }
        Command::Mcp => {
            if std::io::stdin().is_terminal() {
                eprintln!("Waiting for an AI tool to talk to. Ctrl+C ends it.");
            }
            mcp::serve(engine, std::io::stdin().lock(), std::io::stdout().lock())
                .map_err(|e| e.to_string())?;
            Ok((String::new(), 0))
        }
    }
}

fn missing(repo: &Name) -> String {
    format!("GitHub has no public repository {repo}; check the spelling")
}

/// Every kind with its searches, and the file for your own.
fn list_kinds() -> Shown {
    if let Some(why) = kinds::problem() {
        return Err(why.to_string());
    }
    let mut out = String::new();
    for kind in kinds::all() {
        let stars = match kind.min_stars {
            0 | 1 => "any number of stars".to_string(),
            n => format!("{n} stars or more"),
        };
        out += &format!("{}: {} ({stars})\n", kind.name, kind.about);
        out += &format!("  topics  {}\n", kind.topics.join(", "));
        if !kind.words.is_empty() {
            out += &format!("  words   {}\n", kind.words.join(", "));
        }
        out.push('\n');
    }
    if let Some(path) = kinds::file() {
        let state = if path.exists() {
            "Your own kinds are in"
        } else {
            "For your own kinds, make"
        };
        out += &format!(
            "{state} {}, like this:\n\n{}\n",
            path.display(),
            kinds::EXAMPLE
        );
        out += "A name from the list above adds your topics and words to that kind.\n";
    }
    Ok((out, 0))
}

fn find(engine: &Engine, options: &Find) -> Shown {
    let mut skip = options.page.skip as usize;
    let mut chosen: Vec<&'static Kind> = Vec::new();
    for kind in &options.kinds {
        if !chosen.contains(kind) {
            chosen.push(*kind);
        }
    }
    if options.surprise {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let seed = now.map_or(1, |now| now.as_nanos() as u64);
        (chosen, skip) = surprise(kinds::all(), seed);
        let names: Vec<&str> = chosen.iter().map(|kind| kind.name).collect();
        eprintln!("revivable find {} --skip {skip}", names.join(" "));
    } else if chosen.is_empty() {
        chosen = vec![kinds::parse("osint")?, kinds::parse("business")?];
    }
    let request = Request::Find {
        kinds: chosen,
        filter: options.filter.filter(50, options.active),
        min_stars: options.filter.min_stars,
        skip,
        limit: options.page.limit as usize,
    };
    list(engine, &request, options.page.sort, &options.output)
}

fn check(engine: &Engine, repos: Vec<Name>, output: &Output) -> Shown {
    let asked = repos.len();
    let first = repos[0].clone();
    let mut outcome = ask(engine, &Request::Check(repos), Sort::Wanted)?;
    let gone = asked.saturating_sub(outcome.items.len());
    match outcome.items.as_slice() {
        [] => return Err(missing(&first)),
        [item] if asked == 1 => {
            let text = if output.json {
                format!("{:#}\n", item.json())
            } else if output.markdown {
                item.markdown()
            } else if output.table {
                report::table(&outcome.items)
            } else {
                view::paint(&view::detail(item, width()))
            };
            return Ok((text, 0));
        }
        _ => {}
    }
    if gone > 0 {
        outcome.notes.push(format!(
            "{gone} of the {asked} were not found, or are the same project under another name."
        ));
    }
    Ok((show(outcome, output), 0))
}

fn keep(engine: &Engine, repos: Vec<Name>, removes: bool, output: &Output) -> Shown {
    let shortlist = Shortlist::usual()?;
    if repos.is_empty() {
        return list(engine, &Request::Kept(shortlist), Sort::Wanted, output);
    }
    let mut out = String::new();
    if removes {
        for repo in &repos {
            let what = if shortlist.remove(&repo.to_string())? {
                "taken off"
            } else {
                "was not on"
            };
            out += &format!("{repo} {what} your shortlist\n");
        }
        return Ok((out, 0));
    }
    let outcome = ask(engine, &Request::Check(repos.clone()), Sort::Wanted)?;
    if outcome.items.is_empty() {
        return Err(missing(&repos[0]));
    }
    for item in &outcome.items {
        let what = if shortlist.add(item)? {
            "is on your shortlist now"
        } else {
            "was on your shortlist already"
        };
        out += &format!("{} {what}\n", item.name());
    }
    let gone = repos.len().saturating_sub(outcome.items.len());
    if gone > 0 {
        out += &format!("{gone} of the {} were not found\n", repos.len());
    }
    out += &format!("It is kept in {}\n", shortlist.path().display());
    Ok((out, u8::from(gone > 0)))
}

fn list(engine: &Engine, request: &Request, sort: Sort, output: &Output) -> Shown {
    ask(engine, request, sort).map(|outcome| (show(outcome, output), 0))
}

/// Runs a request, with a line of progress for people.
fn ask(engine: &Engine, request: &Request, sort: Sort) -> Result<Outcome, String> {
    let is_watched = std::io::stderr().is_terminal();
    let (total, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let say = |text: &str| {
        if is_watched {
            eprint!("\r{text:<40}\r{text}");
        }
    };
    say("Asking...");
    let outcome = engine.run(request, sort, &|event| match event {
        Event::Total(n) => total.store(n, Ordering::Relaxed),
        Event::Found(_) | Event::LeftOut => {
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            say(&format!(
                "Checked {done} of {}",
                total.load(Ordering::Relaxed)
            ));
        }
    });
    if is_watched {
        eprint!("\r{:<40}\r", "");
    }
    outcome
}

fn width() -> usize {
    let is_screen = std::io::stdout().is_terminal();
    let size = is_screen.then(terminal::size).and_then(Result::ok);
    // A few terminals say 0.
    let columns = size.map_or(100, |(columns, _)| usize::from(columns));
    if columns == 0 {
        80
    } else {
        columns.saturating_sub(1).clamp(40, 110)
    }
}

fn show(outcome: Outcome, output: &Output) -> String {
    if output.json {
        let mut all = match outcome.more {
            Value::Object(more) => Value::Object(more),
            _ => json!({}),
        };
        all["notes"] = json!(outcome.notes);
        all["next_skip"] = json!(outcome.next);
        all["projects"] = outcome.items.iter().map(Item::json).collect();
        format!("{all:#}\n")
    } else if output.markdown {
        report::markdown(&outcome.items)
    } else if output.table {
        report::table(&outcome.items)
    } else {
        let mut notes = outcome.notes;
        notes.extend(
            outcome
                .next
                .map(|next| format!("The next ones: --skip {next}")),
        );
        view::paint(&view::list(&outcome.items, &notes, width()))
    }
}
