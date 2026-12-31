# Changelog

## 2.2.0 - 2026-12-31

- New kinds for `find`: `trackers` (code for BitTorrent trackers and their websites), `torrents` (clients, libraries, search and streaming) and `seedbox` (autodl, RSS, rTorrent and Deluge add-ons, Sonarr and friends).
- New: these kinds also search names and descriptions, because projects given up before 2017 have no GitHub topics. Each kind has its own fewest stars.
- New: your own kinds, in a small file. `revivable kinds` shows what every kind searches and where that file goes.
- New: `revivable like OWNER/NAME`, and `m` in the full-screen view: projects that share topics and words with a given one, with what they share. AI tools get it as `like`.
- New: a shortlist. `revivable keep`, or `f`, remembers a project, and later says what changed: a new answer, new commits, more stars, archived or renamed.
- New: commits by year, as a line for every project in a list and a chart for an open one. Counting them adds one or two seconds to a list.
- New look for the full-screen view, with six colour themes. `t` changes them.
- Changed: `search` shows projects that say the words about themselves before those that only mention them in the README, and leaves out link lists and courses. `--raw` still gives everything.
- New: a project without a description is introduced by the first sentence of its README.
- New: a note when PHP code is from before PHP 7 or PHP 8, or Python code from the time of Python 2. The takeover plan says how to try old websites safely.
- Fixed: projects that work on a branch of their own, such as `development`, and leave the main one alone between releases no longer count as quiet. The answer names the branch.
- The full-screen view shows what a kind searches before you start, and `l` sets the language there too.
- JSON has new fields: `active_branch`, `readme_opening`, `aged`, `commits_by_year` and `since_kept`. `found_under` can now be words in quotes. None were removed or renamed.

## 2.1.0 - 2026-12-24

- New: `revivable wanted` works without a GitHub login. It reads the list that is made every Monday, with the same filters and the same details. The full-screen view does too, and says which entries need a login.
- New: `wanted --saved` reads that list when you are logged in, which takes a second instead of minutes for long lists. `--saved FILE` reads one you made with `--json`.
- New: the [weekly list](https://github.com/Brutus1066/revivable/blob/wanted/README.md) is sorted by language and shows what is new this week. It is also there [as JSON](https://raw.githubusercontent.com/Brutus1066/revivable/wanted/wanted.json), and as a [page you can search](https://kindware.dev/wanted/).
- Fixed: `check`, and with it `brief` and the full-screen view, did not see an owner's issue asking for a maintainer when the project had recent commits.
- Fixed: some requests were quoted without the request itself, because it stood behind a badge or at the end of a long sentence. Requests in hidden HTML comments no longer count.
- JSON has new fields: `fully_read` for each project, and `made`, the day of the list, for `wanted`. None were removed or renamed.

## 2.0.0 - 2026-12-23

- New: `wanted` finds projects whose owner is asking for a maintainer, in an open issue, the README or the description, and shows the exact words. A [public list](https://github.com/Brutus1066/revivable/blob/wanted/README.md) is made from it every week.
- New: a full-screen view when you type `revivable` on its own. Results appear while GitHub answers, with the list and one project side by side. It replaces the numbered menu.
- New: how much a project is really used: downloads from npm, crates.io, PyPI, Packagist and RubyGems, and their marks for deprecated packages. `--github-only` leaves them out.
- New: `brief` writes a plan for taking a project over, for you or a coding agent.
- New: `deps` shows which direct dependencies of a folder went quiet and who carries them on, with `--strict` for automatic checks.
- New: `stars` does the same for the projects you starred.
- New: `mcp` serves the answers to AI tools.
- New: the open issues with the most votes, when the owner was last active elsewhere, and how many people wrote the project.
- New: five more kinds (ai, games, media, desktop, learning), `find --surprise`, `search --raw`, `--sort used` and `new`, and `--table`.
- New: builds for macOS, on Apple and Intel processors.
- The text output has a new look that uses the width and theme of your terminal, with plain letters where the font may lack the rest.
- Changed: an owner's request is an answer of its own, `owner_asks_for_a_maintainer` in JSON, where such projects used to be active or worth a look.
- `check` takes several projects. JSON has new fields; none were removed or renamed.

## 1.0.0 - 2026-12-22

- New: `find` brings a mix of quiet projects of one or more kinds: osint, business, privacy, selfhosted, developer and data. It takes turns between many GitHub topics and leaves out lists of links and courses. `--active` finds living projects instead.
- New: a menu when you type `revivable` on its own. Pick a number from the list to see everything about that project, or save a report.
- New: what people did in the last year (issues, pull requests, forks), and projects that people still ask for come first. `--sort stars` brings back the old order.
- New: website, topics, what the licence allows, tests, automatic checks and Docker file, and links to the issues.
- New: `--archived` for projects their owner has archived.
- Fixed: a small fork of a very popular project was called its successor. A successor now also needs one star for every 1000 of the project.
- Smaller requests to GitHub, so that large searches time out less often.
- JSON has new fields; none were removed or renamed. The text output has changed.
- The Windows installer keeps entries such as `%USERPROFILE%\bin` in your PATH as they are, and no longer uses GitHub's API, whose hourly limit could stop it.

## 0.2.0 - 2026-12-10

- Every result shows its GitHub link, and a project that moved on shows where it went.
- JSON has a `url` for each project, successor and lead.
- Installers for Windows and Linux put `revivable` on your PATH, after checking the download's SHA-256.
- Asks GitHub again, twice, when it is too busy or times out, instead of answering UNCLEAR at once.
- Say "1 project", not "1 projects", while checking.

## 0.1.0 - 2026-12-09

First release.

- `check` looks at one project: its activity, licence, README notice, and who carries it on.
- `search` finds quiet projects and checks each one.
- Finds successors that GitHub does not list as forks, by their shared commits.
- JSON and Markdown output.
