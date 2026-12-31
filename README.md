# revivable

Popular open-source projects ask for a new maintainer every week, and hardly anyone sees it. revivable finds them, right in your terminal: projects whose **owner is asking for help**, and quiet ones that people still download by the million.

![revivable in a terminal: it changes its colours, lists quiet torrent trackers, opens the dead WhatCD Gazelle, and finds the version that is still alive](https://raw.githubusercontent.com/Brutus1066/revivable/main/docs/revivable.gif)

*Real answers from GitHub on 31 December 2026; the waiting is shortened.*

Found on 23 December 2026, with the owner's own words:

| Project | Stars | The owner says |
|---|---:|---|
| [sequelize/sequelize](https://github.com/sequelize/sequelize) | 30,391 | "Seeking New Maintainers for Sequelize!" |
| [ether/etherpad](https://github.com/ether/etherpad) | 18,676 | "We are actively looking for maintainers." |
| [PyGithub/PyGithub](https://github.com/PyGithub/PyGithub) | 7,828 | "We're actively seeking maintainers that will triage issues and pull requests and cut releases." |
| [burnash/gspread](https://github.com/burnash/gspread) | 7,506 | "Maintainer needed" (33.5 million downloads a month) |
| [DATA-DOG/go-sqlmock](https://github.com/DATA-DOG/go-sqlmock) | 6,575 | "Looking for maintainers" |

**The whole list of almost 300 projects, made again every Monday: [search it in your browser](https://kindware.dev/wanted/), [read it on GitHub](https://github.com/Brutus1066/revivable/blob/wanted/README.md) by language, or type `revivable wanted`.** None of them needs a login.

## Install

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Brutus1066/revivable/main/install.ps1 | iex
```

On Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/Brutus1066/revivable/main/install.sh | sh
```

Both download the newest release, check its SHA-256, and put `revivable` on your PATH: `%LOCALAPPDATA%\Programs\revivable` on Windows, `~/.local/bin` elsewhere. Run them again to update. No administrator rights needed.

Or download a file from [Releases](https://github.com/Brutus1066/revivable/releases), or build it with Rust 1.89 or newer:

```sh
cargo install revivable --locked
```

Try it: `revivable wanted --language python` works right away, from the weekly list. Everything else asks GitHub's search, which needs a login. If you use [`gh`](https://cli.github.com), run `gh auth login` once. Otherwise set `GH_TOKEN` to a token; one without any permissions is enough.

## Start here

Type `revivable`. Choose with the arrow keys and Enter; `?` shows all keys, `o` opens a project in your browser, `b` saves a plan for taking it over, `m` finds more like it, `f` keeps it on your shortlist and `t` changes the colours. The top line always shows the same thing as a command, so you can move on to these when you like:

| Command | What you get |
|---|---|
| `revivable wanted` | Projects whose owner is looking for a maintainer, with the request |
| `revivable find games media` | A mix of quiet projects of some kinds |
| `revivable find trackers -l php` | Old BitTorrent tracker code written in PHP |
| `revivable like WhatCD/Gazelle` | Projects of the same sort, dead or alive |
| `revivable keep WhatCD/Gazelle` | Puts it on your shortlist |
| `revivable keep` | The shortlist, and what changed since |
| `revivable kinds` | What each kind searches, and how to add your own |
| `revivable find --surprise` | A random corner of GitHub, for ideas |
| `revivable search terminal music` | Quiet projects with your words |
| `revivable check OWNER/NAME` | Everything about one project, or several |
| `revivable brief OWNER/NAME` | A plan for taking it over, for you or a coding agent |
| `revivable deps .` | Which of your direct dependencies went quiet, and who carries them on |
| `revivable stars` | Which projects you starred went quiet |
| `revivable mcp` | The same answers for AI tools |

## What it tells you

- **Does the owner want help?** Open issues by the owner, and the README and description, with the exact words and a link. It also shows when the owner was last active elsewhere.
- **Is it still used?** Downloads from npm, crates.io, PyPI, Packagist and RubyGems, only when the registry names this very project as the package's home. Marks such as npm's "deprecated" too.
- **What do people want from it?** The open issues with the most votes, and how many issues, pull requests and forks came in the last year.
- **Does someone already carry it on?** Forks with real work, and copies that GitHub does not list as forks, found by their shared commits.
- **May you use the code?** The licence, and what it allows in one line.

There are no scores. Only facts with links, so you can judge for yourself.

```
$ revivable deps .
| WORTH A LOOK 1
   1  left-pad/left-pad                                                                     * 1,301
      quiet for 7 years 9 months - JavaScript - MIT - 53 KB - npm left-pad
      8.0M downloads a month, npm left-pad
      npm: use String.prototype.padStart()

| MOVED ON 1
   2  request/request                                                                      * 25,464
      The fork postmanlabs/postman-request carries it on.
      quiet for 6 years 10 months - JavaScript - Apache-2.0 - 2 MB - npm request
      58.4M downloads a month, npm request
      -> now at https://github.com/postmanlabs/postman-request
```

(shortened)

## More like this

`revivable like OWNER/NAME`, or `m` in the full-screen view, finds projects that say the same about themselves: shared topics, and shared words in the name and description, where rare ones count for more. Every result says what it shares. For [autodl-irssi](https://github.com/autodl-community/autodl-irssi), which stopped in 2020, it finds the living [autobrr](https://github.com/autobrr/autobrr); for WhatCD's Gazelle, the version OPSnet still works on. `--pulse active` shows only the living ones, `--pulse quiet` only the quiet ones.

![A list of projects like WhatCD Gazelle, each with its commits by year](https://raw.githubusercontent.com/Brutus1066/revivable/main/docs/like.png)

No AI model is involved, so the same question gives the same answer until GitHub changes. A project that says little about itself finds little.

## Your shortlist

`f` in the full-screen view, or `revivable keep OWNER/NAME`, remembers a project with its stars, its last commit and the answer of that day. `revivable keep` then shows what changed, such as `was "Worth a look", now "Still active", new commits`. It is one small file on your computer: `%APPDATA%\revivable\kept.json`, or `~/.config/revivable/kept.json`. `--remove` takes projects off again.

## Its life in one line

The small columns next to a project are its commits, one sign for each year up to this one. Busy years stand high and glow, quiet years are dots. An open project shows the same as a chart. The commits are counted from 2008 on, bots included, on the main branch or on the one where the work goes on.

## The takeover plan

`revivable brief OWNER/NAME > plan.md` writes down what to do and in which order: ask the owner first (with a draft to put in your own words), what the licence asks of you, what people want, who else is working on it, and the first steps with the usual build and test commands for the language. It ends with rules for a coding agent, such as reading scripts before running them and not posting anything without your yes.

## With AI tools

revivable speaks the Model Context Protocol, so an assistant can look for projects itself. For Claude Code:

```sh
claude mcp add revivable -- revivable mcp
```

Other tools want the command `revivable` with the argument `mcp`. It offers `wanted`, `find`, `search`, `like`, `check` and `brief`, all read-only. Then you can ask in your own words, such as "find me an old PHP torrent tracker with a clear licence, and tell me who still works on something like it", and the AI tool gets facts to answer with instead of its memory.

## In scripts and automatic checks

`--json` gives everything, `--markdown` a report, `--table` a short table for a README. The weekly list is there [as JSON](https://raw.githubusercontent.com/Brutus1066/revivable/wanted/wanted.json) too, with the day each project was first on it.

`revivable deps --strict` exits with 1 when a direct dependency needs a look, and with 2 when some could not be checked. It reads package.json, Cargo.toml, pyproject.toml, requirements.txt, composer.json, Gemfile and go.mod. Quiet can also mean finished, so treat it as a reminder, not an alarm.

Otherwise every answer exits with 0, and errors with 2.

## Options

| Kind for `find` | |
|---|---|
| `osint` | Open-source intelligence, recon and threat hunting |
| `business` | Customers, invoices, stock, shops, bookings and staff |
| `privacy` | Encryption, passwords, anonymity and metadata |
| `selfhosted` | Things to run on your own server |
| `developer` | Command-line and programming tools |
| `data` | Scraping, documents, maps and charts |
| `ai` | Chatbots, speech, vision and language models |
| `games` | Engines, emulators, mods and whole games |
| `media` | Music, video, pictures and podcasts |
| `desktop` | Launchers, editors, file and window managers |
| `learning` | School, languages, maths and recipes |
| `trackers` | Code for BitTorrent trackers and their websites, old and new |
| `torrents` | BitTorrent clients, libraries, search and streaming |
| `seedbox` | Automation: autodl, RSS, rTorrent and Deluge add-ons, Sonarr and friends |

### Old code without labels

Most kinds search GitHub's topics. Those only exist since 2017, and a project given up before that has none, so `trackers`, `torrents` and `seedbox` also search names and descriptions, for words such as `tbdev`, `xbtit` or `autodl irssi`. `trackers` shows projects with any number of stars, because the old ones have few. It finds the source of TorrentBits, TBDev, TorrentTrader, U-232, WhatCD's Gazelle and many smaller ones.

Old PHP code comes with a note when it is from before PHP 7 or PHP 8. Treat an old website as unsafe until you have checked it: run it on your own computer, not on the internet.

### Your own kinds

Make a file `%APPDATA%\revivable\kinds.toml` on Windows, or `~/.config/revivable/kinds.toml` elsewhere:

```toml
[irc]
about = "chat clients, bots and bouncers"
topics = ["irc", "irc-bot", "irc-client"]
words = ["irc bouncer"]
min_stars = 20
```

Then `revivable find irc` works, and `irc` is in the full-screen view too. A name from the table above adds your topics and words to that kind. `REVIVABLE_KINDS` can name another file, for example one you share with friends.

| Option | |
|---|---|
| `-l`, `--language NAME` | Such as `rust` or `"c++"` |
| `--min-stars N` | Fewest stars (`wanted` and `search`: 100, `find`: 50, or fewer for kinds with small projects) |
| `--sort ORDER` | `wanted` (most requests and votes), `stars`, `used` (most downloads) or `new` |
| `--limit N`, `--skip N` | How many to show, and where to start |
| `--quiet-years N` | Nothing pushed for this many years (`find` and `search`: 3) |
| `--license NAME` | GitHub's short name, such as `mit` |
| `--archived` | Only projects their owner has archived |
| `--max-size KB` | Largest repository size |
| `--active` | `find`: projects that are alive, to use or to help |
| `--topic NAME` | `search`: a GitHub topic, such as `cli` |
| `--raw "QUERY"` | `search`: [GitHub's own search language](https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories) |
| `--years N` | `wanted`: how old an open request may be (2) |
| `--saved [FILE]` | `wanted`: read the weekly list, or a file made with `--json`, instead of asking GitHub |
| `--github-only` | Do not ask the package registries |
| `--ascii` | Plain letters instead of stars and bars |

`revivable COMMAND --help` lists what each command takes. The full-screen view has six colour themes: `ember`, `tide`, `phosphor`, `orchid`, the light `paper`, and `terminal`, which uses your terminal's own colours and background. `t` changes them and the choice is remembered; `REVIVABLE_THEME` sets one. `NO_COLOR` turns colours off, until you choose a theme. Checking 16 projects takes about half a minute; in the full-screen view they appear as they come in.

![Four of the colour themes: tide, phosphor, orchid and paper](https://raw.githubusercontent.com/Brutus1066/revivable/main/docs/themes.png)

## The answers

| Answer | Meaning |
|---|---|
| **OWNER ASKS FOR A MAINTAINER** | In an open issue, the README or the description. Read the request: sometimes it is only for a part, such as a plugin. |
| **WORTH A LOOK** | It is quiet, it has a licence GitHub recognises, and no successor was found. Quiet means no work by a person for a year on any branch, or a README or archive mark that says it stopped. |
| **NO CLEAR LICENCE** | The same, but GitHub finds no licence or does not recognise it. Sort that out first. |
| **MOVED ON** | Someone carries it on, and it says who. |
| **STILL ACTIVE** | People have worked on it in the last year. |
| **UNCLEAR** | Not everything could be read, so there is no answer. |

## What counts as a successor

It must have a commit by a person in the last year, and one of these:

- The project's README sends people there.
- It contains the project's own commits, even though GitHub does not list it as a fork, and has enough stars.
- It is a fork with at least 10 commits of its own and enough stars.
- The project is itself a fork, and this is the original.

Enough stars means 10, or one for every 1000 stars of the project if that is more: a copy with 28 stars does not take over from 268,000. Smaller ones are listed as "Also active", so you can judge them yourself. A matching name alone counts for nothing. Commits by bots such as Dependabot are ignored.

## What it does not mean

- Quiet can mean finished. Some small tools need no more commits.
- A request in a README can be old, and the place may be taken. The dates are there; ask before you plan.
- It can miss a successor, such as a rewrite with a new name that nobody mentions. Read the project's newest issues before you start.
- It understands requests and notices in English, near the top of a README in the main folder.
- Downloads count machines as well as people, and RubyGems only gives a total since the beginning.
- `find` trusts the topics and words that owners choose, so now and then something lands under the wrong kind.
- The licence is GitHub's reading of the file, and its one-line meaning is a summary, not legal advice.

## What leaves your computer

Requests to GitHub, with your token (the weekly list is fetched without it), and requests to the package registries (npm, crates.io, PyPI and pypistats.org, Packagist, RubyGems), which only see package names and never your token. `--github-only` leaves the registries out. `deps` sends the names of your direct dependencies, so do not use it on a folder whose dependencies are secret.

It changes nothing on GitHub: it never posts, forks or stars. Your shortlist and colour theme are small files on your own computer, and are sent nowhere; only the names on the shortlist are looked up on GitHub when you open it. Private repositories are left out.

## Is your project on the list, or missing?

The list only repeats public requests by a project's own people. Close the issue or change the README, and it is gone the next week. To get on it, open an issue titled "Looking for a maintainer" in your own repository, or say so near the top of your README.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer. By [Kindware](https://kindware.dev).
