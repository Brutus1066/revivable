use clap::{Args, Parser, Subcommand};
use revivable::collect::{self, Filter};
use revivable::date::{today, years_before};
use revivable::github::{Api, token};
use revivable::name::Name;
use revivable::report::{self, Item};
use revivable::verdict::decide;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;

/// Find quiet open-source projects worth reviving, and see whether someone
/// already carries them on.
#[derive(Parser)]
#[command(
    version,
    after_help = "Examples:
  revivable check plietar/librespot
  revivable search --language rust --min-stars 500 --quiet-years 4
  revivable search terminal music --license mit"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Look closely at one project
    Check {
        /// OWNER/NAME or its github.com address
        #[arg(value_parser = Name::parse)]
        repo: Name,
        #[command(flatten)]
        output: Output,
    },
    /// Find quiet projects and check each one
    Search(Search),
}

#[derive(Args)]
struct Search {
    /// Words in the name, description or README
    words: Vec<String>,
    /// Such as rust or "c++"
    #[arg(short, long)]
    language: Option<String>,
    /// GitHub's short name, such as mit or apache-2.0
    #[arg(long, visible_alias = "licence")]
    license: Option<String>,
    /// A GitHub topic, such as cli
    #[arg(long)]
    topic: Option<String>,
    /// Fewest stars
    #[arg(long, value_name = "N", default_value_t = 100)]
    min_stars: u64,
    /// Nothing pushed for this many years
    #[arg(long, value_name = "N", default_value_t = 3,
          value_parser = clap::value_parser!(u32).range(1..=20))]
    quiet_years: u32,
    /// Largest repository size
    #[arg(long, value_name = "KB")]
    max_size: Option<u64>,
    /// How many to check, up to 100
    #[arg(long, value_name = "N", default_value_t = 15,
          value_parser = clap::value_parser!(u32).range(1..=100))]
    limit: u32,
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
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Check { repo, output } => check(&repo, &output),
        Command::Search(options) => search(options),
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

fn assess(api: &Api, names: &[Name], today: &str) -> Result<Vec<Item>, String> {
    let since = years_before(today, 1);
    let found = collect::assess(api, names, &since)?;
    let judge = |evidence| Item {
        decision: decide(&evidence, &since),
        evidence,
    };
    Ok(found.into_iter().flatten().map(judge).collect())
}

fn check(repo: &Name, output: &Output) -> Result<String, String> {
    let api = Api::new(token()?);
    let items = assess(&api, std::slice::from_ref(repo), &today())?;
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

fn search(options: Search) -> Result<String, String> {
    let today = today();
    let words = options.words.join(" ");
    let filter = Filter {
        words: Some(words).filter(|words| !words.trim().is_empty()),
        language: options.language,
        licence: options.license,
        topic: options.topic,
        min_stars: options.min_stars,
        max_size_kb: options.max_size,
        quiet_since: years_before(&today, options.quiet_years),
    };
    let api = Api::new(token()?);
    let (names, total) = collect::search(&api, &filter, options.limit as usize)?;
    if std::io::stderr().is_terminal() && !names.is_empty() {
        let noun = if names.len() == 1 {
            "project"
        } else {
            "projects"
        };
        eprintln!("Checking {} {noun}...", names.len());
    }
    let mut items = assess(&api, &names, &today)?;
    items.sort_by_key(|item| {
        let stars = item.evidence.project.stars;
        (item.decision.verdict, std::cmp::Reverse(stars))
    });
    Ok(if options.output.json {
        let list: Vec<_> = items.iter().map(Item::json).collect();
        let all = serde_json::json!({ "total": total, "projects": list });
        format!("{all:#}\n")
    } else if options.output.markdown {
        let list: Vec<_> = items.iter().map(Item::markdown).collect();
        list.join("\n")
    } else {
        report::list(&items, total)
    })
}
