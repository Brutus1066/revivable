# Changelog

## Unreleased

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
