mod menu;

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use revivable::collect::{self, Filter};
use revivable::date::{today, years_before};
use revivable::github::{Api, token};
use revivable::kinds::{self, Kind};
use revivable::name::Name;
use revivable::report::{self, Item};
use revivable::verdict::decide;
use std::cmp::Reverse;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;

/// Find quiet open-source projects worth reviving, and see whether someone
/// already carries them on.
#[derive(Parser)]
#[command(
    version,
    after_help = "Examples:
  revivable                              the menu
  revivable find osint business          a mix of both
  revivable find business --active       living ones, to use or to help
  revivable check plietar/librespot
  revivable search --language rust --min-stars 500 --quiet-years 4
  revivable search terminal music --license mit"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Find a mix of quiet projects of some kinds
    #[command(after_help = kinds_help())]
    Find(Find),
    /// Look closely at one project
    Check {
        /// OWNER/NAME or its github.com address
        #[arg(value_parser = Name::parse)]
        repo: Name,
        #[command(flatten)]
        output: Output,
    },
    /// Search quiet projects by words, language and more
    Search(Search),
}

fn kinds_help() -> String {
    let lines: Vec<String> = kinds::KINDS
        .iter()
        .map(|kind| format!("  {:<11} {}", kind.name, kind.about))
        .collect();
    format!("Kinds:\n{}", lines.join("\n"))
}

#[derive(Clone, Copy, Default, ValueEnum)]
enum Sort {
    /// Most new issues and pull requests in the last year first
    #[default]
    Wanted,
    /// Most stars first
    Stars,
}

#[derive(Args, Default)]
struct FilterArgs {
    /// Such as rust or "c++"
    #[arg(short, long)]
    language: Option<String>,
    /// GitHub's short name, such as mit or apache-2.0
    #[arg(long, visible_alias = "licence")]
    license: Option<String>,
    /// Fewest stars (search: 100, find: 50)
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
struct Find {
    /// One or more kinds; without any, osint and business
    #[arg(value_name = "KIND", value_parser = kinds::parse)]
    kinds: Vec<&'static Kind>,
    /// Projects that are alive instead, to use or to help
    #[arg(long, conflicts_with_all = ["archived", "quiet_years"])]
    active: bool,
    #[command(flatten)]
    filter: FilterArgs,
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
    #[command(flatten)]
    output: Output,
}

impl Default for Find {
    fn default() -> Self {
        Self {
            kinds: Vec::new(),
            active: false,
            filter: FilterArgs::default(),
            skip: 0,
            limit: 16,
            sort: Sort::default(),
            output: Output::default(),
        }
    }
}

#[derive(Args, Default)]
struct Search {
    /// Words in the name, description or README
    words: Vec<String>,
    /// A GitHub topic, such as cli
    #[arg(long)]
    topic: Option<String>,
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

#[derive(Args, Default)]
struct Output {
    /// Machine-readable output
    #[arg(long)]
    json: bool,
    /// A report to save or paste
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Some(Command::Find(options)) => token().and_then(|token| {
            let (items, note) = find(&Api::new(token), &options)?;
            Ok(show(&items, &options.output, serde_json::json!({}), &note))
        }),
        Some(Command::Check { repo, output }) => check(&repo, &output),
        Some(Command::Search(options)) => search(&options),
        // Scripts and pipes get the help, as before.
        None if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => menu::run(),
        None => {
            let _ = write!(
                anstream::stderr(),
                "{}",
                Cli::command().render_help().ansi()
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(text) => {
            let mut out = anstream::stdout().lock();
            let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
            ExitCode::SUCCESS
        }
        Err(text) => {
            let _ = writeln!(anstream::stderr(), "error: {}", report::clean(&text));
            ExitCode::from(2)
        }
    }
}

type Found = (Name, Option<&'static str>);

fn assess(api: &Api, found: &[Found], today: &str) -> Result<Vec<Item>, String> {
    let since = years_before(today, 1);
    let names: Vec<Name> = found.iter().map(|(name, _)| name.clone()).collect();
    let evidence = collect::assess(api, &names, &since)?;
    let judge = |(evidence, (_, topic)): (Option<_>, &Found)| {
        let evidence = evidence?;
        Some(Item {
            decision: decide(&evidence, &since),
            evidence,
            topic: *topic,
        })
    };
    Ok(evidence.into_iter().zip(found).filter_map(judge).collect())
}

fn check(repo: &Name, output: &Output) -> Result<String, String> {
    let api = Api::new(token()?);
    let items = assess(&api, &[(repo.clone(), None)], &today())?;
    let item = items
        .first()
        .ok_or_else(|| format!("GitHub has no public repository {repo}; check the spelling"))?;
    Ok(if output.json {
        format!("{:#}\n", item.json())
    } else if output.markdown {
        item.markdown()
    } else {
        item.text()
    })
}

/// Checks them all and puts them in order.
fn assess_all(api: &Api, found: &[Found], sort: Sort) -> Result<Vec<Item>, String> {
    if std::io::stderr().is_terminal() && !found.is_empty() {
        let noun = if found.len() == 1 {
            "project"
        } else {
            "projects"
        };
        eprintln!("Checking {} {noun}...", found.len());
    }
    let mut items = assess(api, found, &today())?;
    items.sort_by_key(|item| {
        let project = &item.evidence.project;
        let asked = match sort {
            Sort::Wanted => project.demand.asked(),
            Sort::Stars => 0,
        };
        (item.decision.verdict, Reverse((asked, project.stars)))
    });
    Ok(items)
}

fn show(items: &[Item], output: &Output, more: serde_json::Value, note: &str) -> String {
    if output.json {
        let mut all = more;
        all["projects"] = items.iter().map(Item::json).collect();
        format!("{all:#}\n")
    } else if output.markdown {
        report::markdown(items)
    } else {
        format!("{}{note}", report::list(items))
    }
}

fn search_with(api: &Api, options: &Search) -> Result<(Vec<Item>, u64, String), String> {
    let words = options.words.join(" ");
    let filter = Filter {
        words: Some(words).filter(|words| !words.trim().is_empty()),
        topic: options.topic.clone(),
        ..options.filter.filter(100, false)
    };
    let (names, total) = collect::search(api, &filter, options.limit as usize)?;
    let found: Vec<Found> = names.into_iter().map(|name| (name, None)).collect();
    let items = assess_all(api, &found, options.sort)?;
    let shown = items.len() as u64;
    let note = if (1..total).contains(&shown) {
        format!("\nThese are the {shown} with the most stars, of {total}. --limit shows more.\n")
    } else {
        String::new()
    };
    Ok((items, total, note))
}

fn search(options: &Search) -> Result<String, String> {
    let (items, total, note) = search_with(&Api::new(token()?), options)?;
    let more = serde_json::json!({ "total": total });
    Ok(show(&items, &options.output, more, &note))
}

/// For the menu.
fn search_text(api: &Api, words: String) -> Result<(Vec<Item>, String), String> {
    let options = Search {
        words: vec![words],
        limit: 15,
        ..Search::default()
    };
    search_with(api, &options).map(|(items, _, note)| (items, note))
}

fn find(api: &Api, options: &Find) -> Result<(Vec<Item>, String), String> {
    let mut kinds = Vec::new();
    for kind in &options.kinds {
        if !kinds.contains(kind) {
            kinds.push(*kind);
        }
    }
    if kinds.is_empty() {
        kinds = ["osint", "business"]
            .into_iter()
            .map(kinds::parse)
            .collect::<Result<_, _>>()?;
    }
    let (skip, limit) = (options.skip as usize, options.limit as usize);
    let filter = options.filter.filter(50, options.active);
    let mixed = collect::search_kinds(api, &kinds, &filter, skip + limit)?;
    let found: Vec<Found> = mixed
        .found
        .into_iter()
        .skip(skip)
        .map(|(name, topic)| (name, Some(topic)))
        .collect();
    let items = assess_all(api, &found, options.sort)?;
    let mut note = String::new();
    if !items.is_empty() {
        note = format!(
            "\nA mix from {} GitHub topics.",
            kinds.iter().map(|kind| kind.topics.len()).sum::<usize>()
        );
        if mixed.left_out > 0 {
            note += &format!(" Left out: {} lists, courses and the like.", mixed.left_out);
        }
        if found.len() == limit {
            note += &format!(" The next ones: --skip {}", skip + limit);
        }
        note.push('\n');
    }
    Ok((items, note))
}
