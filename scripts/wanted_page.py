"""Turns the output of `revivable wanted --json` into the public list:

  README.md    to read, by language
  wanted.json  the same for programs, and for revivable without a login
  seen.json    the day each project was first on the list

Usage: wanted_page.py REVIVABLE RAW.json OLD-SEEN.json OUT-FOLDER

OLD-SEEN.json may be missing the first time. Then nothing counts as new.
"""

import json
import re
import subprocess
import sys
import tempfile
from collections import defaultdict
from datetime import date, timedelta
from pathlib import Path

HOME = "https://github.com/Brutus1066/revivable"
# Fewer than this looks like a broken search. Last week's list is better.
FEWEST = 100
# A language needs this many projects for a part of its own.
OWN_PART = 5


def first_days(projects, made, old):
    """The day each project was first on the list, None if before that was noted."""
    seen = dict(old or {})
    for project in projects:
        seen.setdefault(project["name"], made if old else None)
    return seen


def is_new(project, made):
    since = project["listed_since"]
    return bool(since) and date.fromisoformat(made) - date.fromisoformat(since) < timedelta(days=7)


def by_language(projects):
    """(language, its projects), the largest first, and the rest together at the end."""
    groups = defaultdict(list)
    for project in projects:
        groups[project["language"]].append(project)
    own = {name: group for name, group in groups.items() if name and len(group) >= OWN_PART}
    parts = sorted(own.items(), key=lambda part: (-len(part[1]), part[0]))
    rest = [p for p in projects if p["language"] not in own]
    return parts + ([("Other languages", rest)] if rest else [])


def anchors(titles):
    """What GitHub makes of these headings. C, C++ and C# become c, c-1 and c-2."""
    met = defaultdict(int)
    names = []
    for title in titles:
        name = re.sub(r"[^\w-]", "", title.lower().replace(" ", "-"))
        names.append(f"{name}-{met[name]}" if met[name] else name)
        met[name] += 1
    return names


def table(revivable, made, projects):
    """revivable writes the tables, so there is one place that makes text from strangers safe."""
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder, "part.json")
        file.write_text(json.dumps({"made": made, "projects": projects}), encoding="utf-8")
        command = [revivable, "wanted", "--saved", str(file), "--table",
                   "--limit", "500", "--min-stars", "0"]
        text = subprocess.run(command, check=True, capture_output=True).stdout.decode()
    rows = sum(line.startswith("| [") for line in text.splitlines())
    if rows != len(projects):
        raise SystemExit(f"{rows} rows for {len(projects)} projects")
    return text


def page(made, projects, write_table):
    parts = by_language(projects)
    links = zip(parts, anchors(name for name, _ in parts))
    lines = [
        "# Open-source projects looking for a maintainer",
        "",
        f"**{len(projects)} projects** with 100 or more stars whose owner asks for help in an open "
        f"issue, the README or the description. Made on {made} by [revivable]({HOME}), and again "
        "every Monday.",
        "",
        "Read the request first: some are for a part of the work, and some places may be taken. "
        "For everything about one project, including who else is working on it: "
        "`revivable check OWNER/NAME`.",
        "",
        " · ".join(f"[{name}](#{link}) ({len(group)})" for (name, group), link in links),
        "",
    ]
    new = [project for project in projects if is_new(project, made)]
    if new:
        lines += ["## New this week", "", write_table(new)]
    for name, group in parts:
        lines += [f"## {name}", "", write_table(group)]
    lines += [
        'Not on the list? Open an issue titled "Looking for a maintainer" in your own repository, '
        "or say so near the top of its README. To leave it, close the issue or change the README.",
        "",
        "The same list for programs: [wanted.json](wanted.json). In a terminal, without a GitHub "
        "login: `revivable wanted`.",
        "",
    ]
    return "\n".join(lines)


def main(revivable, raw, old_seen, out):
    found = json.loads(Path(raw).read_text(encoding="utf-8"))
    made, projects = found["made"], found["projects"]
    if len(projects) < FEWEST:
        raise SystemExit(f"only {len(projects)} projects, which looks wrong")
    old = Path(old_seen)
    seen = first_days(projects, made, json.loads(old.read_text("utf-8")) if old.exists() else None)
    for project in projects:
        project["listed_since"] = seen[project["name"]]
    # One that somebody else already carries on needs nobody.
    open_ones = [p for p in projects if p["verdict"] == "owner_asks_for_a_maintainer"]
    text = page(made, open_ones, lambda part: table(revivable, made, part))

    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    listed = {"about": f"Open-source projects whose owner asks for a maintainer, by {HOME}",
              "made": made, "projects": projects}
    files = {
        "README.md": text,
        "wanted.json": json.dumps(listed, ensure_ascii=False, separators=(",", ":")) + "\n",
        "seen.json": json.dumps(seen, indent=0, sort_keys=True) + "\n",
    }
    for name, content in files.items():
        (out / name).write_text(content, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    if len(sys.argv) != 5:
        raise SystemExit(__doc__)
    main(*sys.argv[1:])
