# Changelog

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
