# revivable

Find abandoned open-source projects on GitHub that are worth reviving, and see whether someone already carries them on.

![One project that moved to a new repository, and one that nobody has taken over](https://raw.githubusercontent.com/Brutus1066/revivable/main/docs/revivable.png)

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

Look closely at one project:

```sh
revivable check plietar/librespot
```

Find quiet projects and check each one:

```sh
revivable search --language go --topic cli --min-stars 1000
```

```
WORTH A LOOK
  chriswalz/bit  6095 stars, last commit 2023-02-21, Apache-2.0
      https://github.com/chriswalz/bit
      Bit is a modern Git CLI
  abiosoft/ishell  1758 stars, last commit 2021-06-03, MIT
      https://github.com/abiosoft/ishell
      Library for creating interactive cli applications.
      Also active: dolthub/ishell, john-dowling-disk-archive/ishell

MOVED ON
  wallix/awless  4956 stars, last commit 2018-12-10, Apache-2.0
      https://github.com/wallix/awless
      theazz/awless-ro contains its commits and carries it on.
      Now at https://github.com/theazz/awless-ro
```

(shortened)

Every project comes with its link, and so does whoever carries it on. Most terminals open a link when you Ctrl+click it.

Words search names, descriptions and READMEs: `revivable search terminal music`.

| Option for `search` | |
|---|---|
| `-l`, `--language NAME` | Such as `rust` or `"c++"` |
| `--license NAME` | GitHub's short name, such as `mit` |
| `--topic NAME` | A GitHub topic, such as `cli` |
| `--min-stars N` | Fewest stars (100) |
| `--quiet-years N` | Nothing pushed for this many years (3) |
| `--max-size KB` | Largest repository size |
| `--limit N` | How many to check, up to 100 (15) |

Both commands have `--json` for scripts and `--markdown` for a report. Checking 15 projects takes about half a minute.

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
- It contains the project's own commits, even though GitHub does not list it as a fork, and has at least 10 stars.
- It is a fork with at least 10 commits of its own and 10 stars.
- The project is itself a fork, and this is the original.

Smaller ones are listed as "Also active", so you can judge them yourself. A matching name alone counts for nothing. Commits by bots such as Dependabot are ignored.

## What it does not mean

- Quiet can mean finished. Some small tools need no more commits.
- It can miss a successor, such as a rewrite with a new name that nobody mentions. Read the project's newest issues before you start.
- It understands README notices in English, near the top of a README in the main folder.
- `search` starts from GitHub's date of the last push, to any branch. A project with a recent push but no real work is left out; `check` still reads it properly.
- The licence is GitHub's reading of the file, not legal advice.

Before you take over a project, ask its owner. Many are glad to hand it on.

## What leaves your computer

Only requests to GitHub, with your token. It changes nothing there: it never forks, stars or writes. Private repositories are left out of searches and successors.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer. By [Kindware](https://kindware.dev).
