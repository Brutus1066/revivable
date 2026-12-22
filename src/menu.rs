//! The menu: numbered choices, one line of input each, so it works the same
//! in every terminal.

use crate::{Find, assess, find, search_text};
use anstream::{eprintln, print, println};
use anstyle::{AnsiColor, Style};
use revivable::date::today;
use revivable::github::{Api, token};
use revivable::kinds::{KINDS, Kind};
use revivable::name::Name;
use revivable::report::{self, Item};
use std::io::{BufRead, Write};

const KEY: Style = AnsiColor::BrightCyan.on_default().bold();
const DIM: Style = Style::new().dimmed();
const RED: Style = AnsiColor::BrightRed.on_default().bold();

/// One line from the user; `None` at the end of the input.
fn ask(prompt: &str) -> Option<String> {
    print!("  {KEY}{prompt} >{KEY:#} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_string()),
    }
}

pub fn run() -> Result<String, String> {
    println!(
        "\n  {KEY}revivable{KEY:#} {}  {DIM}abandoned projects worth reviving{DIM:#}\n",
        env!("CARGO_PKG_VERSION")
    );
    let api = Api::new(token()?);
    while let Some(shown) = one_choice(&api) {
        if let Err(problem) = shown {
            eprintln!("  {RED}{}{RED:#}\n", report::clean(&problem));
        }
    }
    Ok(String::new())
}

/// `None` to quit.
fn one_choice(api: &Api) -> Option<Result<(), String>> {
    let kinds: Vec<&'static Kind> = KINDS.iter().collect();
    println!("  Find quiet projects");
    println!("   {KEY}[1]{KEY:#} A mix of OSINT and business");
    for (i, kind) in kinds.iter().enumerate() {
        println!(
            "   {KEY}[{}]{KEY:#} {:<11} {}",
            i + 2,
            kind.name,
            kind.about
        );
    }
    println!("  More");
    println!("   {KEY}[a]{KEY:#} Projects that are alive, to use or to help");
    println!("   {KEY}[s]{KEY:#} Search quiet projects by words");
    println!("   {KEY}[c]{KEY:#} Look closely at one project");
    println!("   {KEY}[q]{KEY:#} Quit\n");
    let mut options = Find::default();
    let result = match ask("choose")?.to_ascii_lowercase().as_str() {
        "q" => return None,
        "a" => {
            let known: Vec<&str> = kinds.iter().map(|kind| kind.name).collect();
            println!(
                "  {DIM}{}; Enter for OSINT and business{DIM:#}",
                known.join(", ")
            );
            let typed = ask("kinds")?;
            let words = typed.split([' ', ',']).filter(|word| !word.is_empty());
            match words.map(revivable::kinds::parse).collect() {
                Ok(chosen) => options.kinds = chosen,
                Err(e) => return Some(Err(e)),
            }
            options.active = true;
            find(api, &options)
        }
        "s" => {
            let words = ask("words")?;
            if words.is_empty() {
                return Some(Ok(()));
            }
            search_text(api, words)
        }
        "c" => {
            let typed = ask("OWNER/NAME or link")?;
            return Some(Name::parse(&typed).and_then(|name| {
                let items = assess(api, &[(name, None)], &today())?;
                let item = items.first().ok_or("GitHub has no public project there")?;
                println!("\n{}", item.text());
                Ok(())
            }));
        }
        "1" => find(api, &options),
        typed => {
            let number = typed.parse::<usize>().ok();
            let Some(kind) = number.and_then(|n| kinds.get(n.checked_sub(2)?)) else {
                println!("  {DIM}Type a number or a letter from the list.{DIM:#}\n");
                return Some(Ok(()));
            };
            options.kinds = vec![kind];
            find(api, &options)
        }
    };
    match result {
        Ok((items, note)) => {
            println!("\n{}{note}", report::list(&items));
            look_closer(&items)
        }
        Err(e) => Some(Err(e)),
    }
}

/// `None` to quit.
fn look_closer(items: &[Item]) -> Option<Result<(), String>> {
    while !items.is_empty() {
        println!(
            "\n  {DIM}A number shows everything about that project, w writes a report, \
             Enter goes back.{DIM:#}"
        );
        let typed = ask("number")?.to_ascii_lowercase();
        if typed.is_empty() {
            break;
        }
        if typed == "q" {
            return None;
        }
        if typed == "w" {
            match save(items) {
                Ok(path) => println!("  Saved to {path}"),
                Err(e) => return Some(Err(e)),
            }
            continue;
        }
        let number = typed.trim_end_matches('.').parse::<usize>().ok();
        match number.and_then(|n| items.get(n.checked_sub(1)?)) {
            Some(item) => println!("\n{}", item.text()),
            None => println!("  {DIM}The list goes from 1 to {}.{DIM:#}", items.len()),
        }
    }
    println!();
    Some(Ok(()))
}

/// A new file in the current folder, never over an existing one.
fn save(items: &[Item]) -> Result<String, String> {
    let day = today();
    let names = std::iter::once(format!("revivable-{day}.md"))
        .chain((2..100).map(|n| format!("revivable-{day}-{n}.md")));
    for name in names {
        match std::fs::File::create_new(&name) {
            Ok(mut file) => {
                file.write_all(report::markdown(items).as_bytes())
                    .map_err(|e| format!("could not write {name}: {e}"))?;
                let path = std::path::absolute(&name).unwrap_or_else(|_| name.into());
                return Ok(path.display().to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("could not create {name}: {e}")),
        }
    }
    Err("there are too many reports from today in this folder".into())
}
