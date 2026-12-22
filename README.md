# revivable

Find abandoned open-source projects on GitHub that are worth reviving: OSINT tools, business software and more. See who still wants them, and whether someone already carries them on.

![A mix of quiet OSINT and business projects, each with its link, licence and what people asked for in the last year](https://raw.githubusercontent.com/Brutus1066/revivable/main/docs/revivable.png)

Popular projects go quiet all the time, and the person who picks one up is often hard to find: a fork among thousands, or a new repository that is not marked as a fork at all. revivable looks for them and shows the evidence.

## Install

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Brutus1066/revivable/main/install.ps1 | iex
```

On Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/Brutus1066/revivable/main/install.sh | sh
```

Both download the newest release, check its SHA-256, and put `revivable` on your PATH so it runs from any terminal: `%LOCALAPPDATA%\Programs\revivable` on Windows, `~/.local/bin` on Linux. Run them again to update. No administrator rights needed.

Or download a file from [Releases](https://github.com/Brutus1066/revivable/releases), or build it with Rust 1.89 or newer, on any system:

```sh
cargo install revivable --locked
```

GitHub's search needs a login. If you use [`gh`](https://cli.github.com), run `gh auth login` once. Otherwise set `GH_TOKEN` to a token; one without any permissions is enough.

## Usage

Type `revivable` on its own for a menu. Or ask directly:

```sh
revivable find osint business       # a mix of both; the same as just: revivable find
revivable find business --active    # living projects, to use or to help
revivable check helpyio/helpy       # everything about one project
revivable search terminal music     # your own words
```

`find` looks under many GitHub topics at once and takes one from each in turn, so that you get a real mixture and not the same famous names. Lists of links, tutorials and courses are left out, and it says how many.

```
WORTH A LOOK
   4. helpyio/helpy  helpdesk
      https://github.com/helpyio/helpy
      Helpy is a modern, open source helpdesk customer support application. Features
      include knowledgebase, community discussions and support tickets integrated
      with...
      2466 stars, 111 open issues, Ruby, 88 MB, MIT
      Last commit 2021-10-20. Last year: 1 pull request, 7 forks
      Website http://helpy.io/?source=ghh
   5. s0md3v/ReconDog  subdomain-enumeration
      https://github.com/s0md3v/ReconDog
      Reconnaissance Swiss Army Knife
      2157 stars, 13 open issues, Python, 47 KB, Apache-2.0
      Last commit 2019-04-04. Last year: 1 pull request, 25 forks
      Also active: https://github.com/v664/recondog

MOVED ON
  16. smartstore/SmartStoreNET  ecommerce
      https://github.com/smartstore/SmartStoreNET
      Open Source ASP.NET MVC Enterprise eCommerce Shopping Cart Solution
      Its README sends people to smartstore/Smartstore, which is active.
      ...
      Now at https://github.com/smartstore/Smartstore
```

(shortened, December 2026)

Most terminals open a link when you Ctrl+click it.

| Kind for `find` | |
|---|---|
| `osint` | Open-source intelligence, recon and threat hunting |
| `business` | Customers, invoices, stock, shops, bookings and staff |
| `privacy` | Encryption, passwords, anonymity and metadata |
| `selfhosted` | Things to run on your own server |
| `developer` | Command-line and programming tools |
| `data` | Scraping, documents, maps and charts |

| Option for `find` and `search` | |
|---|---|
| `-l`, `--language NAME` | Such as `rust` or `"c++"` |
| `--license NAME` | GitHub's short name, such as `mit` |
| `--min-stars N` | Fewest stars (`find`: 50, `search`: 100) |
| `--quiet-years N` | Nothing pushed for this many years (3) |
| `--archived` | Only projects their owner has archived |
| `--max-size KB` | Largest repository size |
| `--limit N` | How many to check, up to 100 (`find`: 16, `search`: 15) |
| `--sort wanted` or `stars` | What comes first (`wanted`) |
| `--active` | `find` only: projects that are alive |
| `--skip N` | `find` only: leave out the first N, to see the next ones |
| `--topic NAME` | `search` only: a GitHub topic, such as `cli` |

All commands have `--json` for scripts and `--markdown` for a report. Checking 15 projects takes about half a minute.

## Do people still want it?

A project can be dead and still needed. "Last year" counts the new issues, pull requests and forks that people made in the last year, whether or not anyone answered. Within each answer, projects with the most new issues and pull requests come first. Bots are not counted. It reads the newest 50 of each, so a busy project shows "at least".

`check` also shows what a licence allows in one line, whether there are tests, automatic checks and a Docker file, and links to issues that ask about the project's future.

## The answers

| Answer | Meaning |
|---|---|
| **WORTH A LOOK** | It is quiet, it has a licence GitHub recognises, and no successor was found. Quiet means no work by a person for a year, or a README or archive mark that says it stopped. |
| **NO CLEAR LICENCE** | The same, but GitHub finds no licence or does not recognise it. Sort that out first. |
| **MOVED ON** | Someone carries it on, and it says who. |
| **STILL ACTIVE** | People have worked on it in the last year. |
| **UNCLEAR** | Not everything could be read, so there is no answer. |

Every answer exits with 0. Errors, such as a wrong name or no connection, exit with 2.

## What counts as a successor

It must have a commit by a person in the last year, and one of these:

- The project's README sends people there.
- It contains the project's own commits, even though GitHub does not list it as a fork, and has enough stars.
- It is a fork with at least 10 commits of its own and enough stars.
- The project is itself a fork, and this is the original.

Enough stars means 10, or one for every 1000 stars of the project if that is more: a copy with 28 stars does not take over from 268,000. Smaller ones are listed as "Also active", so you can judge them yourself. A matching name alone counts for nothing. Commits by bots such as Dependabot are ignored.

## What it does not mean

- Quiet can mean finished. Some small tools need no more commits.
- It can miss a successor, such as a rewrite with a new name that nobody mentions. Read the project's newest issues before you start.
- It understands README notices in English, near the top of a README in the main folder.
- `search` starts from GitHub's date of the last push, to any branch. A project with a recent push but no real work is left out; `check` still reads it properly.
- `find` trusts the topics that owners choose, so now and then something lands under the wrong one.
- The licence is GitHub's reading of the file, and its one-line meaning is a summary, not legal advice.

Before you take over a project, ask its owner. Many are glad to hand it on.

## What leaves your computer

Only requests to GitHub, with your token. It changes nothing there: it never forks, stars or writes. Private repositories are left out of searches and successors.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer. By [Kindware](https://kindware.dev).
