#!/usr/bin/env python3
"""Publishes TheaBBS's documentation to the GitHub wiki (decision D-69).

The files in the repository are the master copy: `README.md`, `docs/` and
`guides/`. The wiki is made from what is **committed** (HEAD), never from
unsaved edits, so the wiki always matches a commit.

    python3 -I scripts/wiki.py build DIR   writes the pages into DIR, to look at
    python3 -I scripts/wiki.py publish     publishes HEAD's docs to the wiki
    python3 -I scripts/wiki.py diff        shows edits made on the website since
                                           the last publish
    python3 -I scripts/wiki.py accept      after those edits were copied into the
                                           files by hand: lets publish go on

Publishing refuses when the wiki changed on the website since the last
publish (see `diff`), and when a page holds a name from the forbidden list
(`scripts/check-names.sh`). The wiki's clone is kept in `target/wiki/`.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "bmasters-dev/TheaBBS"
BLOB = f"https://github.com/{REPO}/blob/main/"
WIKI_URL = f"https://github.com/{REPO}.wiki.git"
CLONE = ROOT / "target" / "wiki"
STATE = ROOT / "target" / "wiki.published"  # the wiki commit we last pushed
FORBIDDEN = Path(
    os.environ.get(
        "THEABBS_FORBIDDEN",
        Path.home() / "TheaBBS_Secrets" / "forbidden_names.txt",
    )
)
NAME = "bmasters-dev"
EMAIL = "227935806+bmasters-dev@users.noreply.github.com"
HELPER = (
    '!f() { test "$1" = get && echo username=bmasters-dev && '
    'echo "password=$(cat "$HOME/Leah_Secrets/github_token.txt")"; }; f'
)

# Source file -> wiki page name. GitHub shows hyphens as spaces.
PAGES = {
    "README.md": "Home",
    "guides/terminal.md": "Terminal-Guide",
    "guides/admin.md": "Admin-Guide",
    "guides/conf.md": "Configuration-Guide",
    "guides/addons.md": "Add-on-Guide",
    "docs/README.md": "Specifications",
    "docs/architecture.md": "Architecture",
    "docs/screen-format.md": "Screen-Format",
    "docs/expressions.md": "Expressions",
    "docs/protocol.md": "Protocol",
    "docs/data-model.md": "Data-Model",
    "docs/accounts.md": "Accounts",
    "docs/content.md": "Content",
    "docs/e2e.md": "End-to-End-Encryption",
    "docs/addons.md": "Add-ons",
    "docs/terminal.md": "Terminal-Design",
    "docs/admin.md": "Admin-Design",
    "docs/DECISIONS.md": "Decisions",
    "docs/roadmap.md": "Roadmap",
    "CHANGELOG.md": "Changelog",
    "docs/releasing.md": "Releasing",
    "docs/plan-m0-m1.md": "Plan-M0-M1",
    "docs/plan-m2.md": "Plan-M2",
    "docs/plan-m3.md": "Plan-M3",
    "docs/plan-m4.md": "Plan-M4",
    "docs/plan-m5.md": "Plan-M5",
    "docs/plan-m6.md": "Plan-M6",
    "docs/plan-m7.md": "Plan-M7",
    "docs/plan-m8.md": "Plan-M8",
    "docs/plan-m9.md": "Plan-M9",
    "docs/tests/m4-guide-test.md": "Guide-Test-M4",
    "docs/tests/m5-guide-test.md": "Guide-Test-M5",
    "docs/tests/m6-guide-test.md": "Guide-Test-M6",
    "docs/tests/m7-guide-test.md": "Guide-Test-M7",
    "docs/FOR-YOU.md": "For-You",
}

SIDEBAR = [
    ("Guides", ["Terminal-Guide", "Admin-Guide", "Configuration-Guide", "Add-on-Guide"]),
    (
        "Specifications",
        [
            "Specifications",
            "Architecture",
            "Screen-Format",
            "Expressions",
            "Protocol",
            "Data-Model",
            "Accounts",
            "Content",
            "End-to-End-Encryption",
            "Add-ons",
            "Terminal-Design",
            "Admin-Design",
        ],
    ),
    (
        "Project",
        [
            "Decisions",
            "Roadmap",
            "Changelog",
            "Releasing",
            "Plan-M0-M1",
            "Plan-M2",
            "Plan-M3",
            "Plan-M4",
            "Plan-M5",
            "Plan-M6",
            "Plan-M7",
            "Plan-M8",
            "Plan-M9",
            "Guide-Test-M4",
            "Guide-Test-M5",
            "Guide-Test-M6",
            "Guide-Test-M7",
            "For-You",
        ],
    ),
]


def run(*args: str, cwd: Path = ROOT, check: bool = True) -> str:
    done = subprocess.run(args, cwd=cwd, capture_output=True, text=True)
    if check and done.returncode != 0:
        sys.exit(f"wiki: `{' '.join(args[:3])}…` failed:\n{done.stderr.strip()}")
    return done.stdout


def title(page: str) -> str:
    return page.replace("-", " ")


def committed(path: str) -> str:
    return run("git", "show", f"HEAD:{path}")


def resolve(ref: str, source: str) -> str | None:
    """A file reference as written in `source` -> its path in the repository."""
    ref = ref.split("#")[0]
    if not ref or "://" in ref:
        return None
    base = Path(source).parent
    for candidate in (base / ref, Path(ref)):
        parts: list[str] = []
        for part in candidate.parts:
            if part == "..":
                if parts:
                    parts.pop()
            elif part != ".":
                parts.append(part)
        path = "/".join(parts)
        if path in PAGES or (ROOT / path).exists():
            return path
    return None


def target(path: str) -> str:
    """Where a link to a repository path goes on the wiki."""
    if path in PAGES:
        return PAGES[path]
    return BLOB + path


TICKED = re.compile(r"`([A-Za-z0-9_./-]+\.md)`")
LINK = re.compile(r"(?<!!)\[([^\]]+)\]\(([^)\s]+)\)")


def convert(source: str, text: str) -> str:
    out = []
    fenced = False
    for line in text.split("\n"):
        if line.lstrip().startswith("```"):
            fenced = not fenced
            out.append(line)
            continue
        if not fenced:

            def link(m: re.Match[str]) -> str:
                path = resolve(m.group(2), source)
                if path is None:
                    return m.group(0)
                anchor = "#" + m.group(2).split("#", 1)[1] if "#" in m.group(2) else ""
                return f"[{m.group(1)}]({target(path)}{anchor})"

            def ticked(m: re.Match[str]) -> str:
                path = resolve(m.group(1), source)
                if path is None or path not in PAGES:
                    return m.group(0)
                return f"[`{m.group(1)}`]({PAGES[path]})"

            line = LINK.sub(link, line)
            # Backticked doc names that are not already a link's text.
            pieces = re.split(r"(\[[^\]]*\]\([^)]*\))", line)
            line = "".join(
                p if p.startswith("[") and "](" in p else TICKED.sub(ticked, p)
                for p in pieces
            )
        out.append(line)
    return "\n".join(out)


def build(into: Path) -> None:
    into.mkdir(parents=True, exist_ok=True)
    head = run("git", "rev-parse", "--short", "HEAD").strip()
    for source, page in PAGES.items():
        body = convert(source, committed(source))
        note = (
            f"*This page is published from [`{source}`]({BLOB}{source}) in the "
            f"repository (commit `{head}`). Edit the file there: an edit made "
            f"here is copied back before the next publish.*\n\n"
        )
        # The mascot (D-71) is copied into the wiki, where pages can show it.
        body = body.replace('src="assets/logo/theabbs.svg"', 'src="theabbs.svg"')
        (into / f"{page}.md").write_text(note + body.rstrip("\n") + "\n")
    (into / "theabbs.svg").write_bytes((ROOT / "assets" / "logo" / "theabbs.svg").read_bytes())
    lines = ["**[Home](Home)**", "", f"**[Issues](https://github.com/{REPO}/issues)**", ""]
    for heading, pages in SIDEBAR:
        lines.append(f"**{heading}**")
        lines.append("")
        lines += [f"- [{title(p)}]({p})" for p in pages]
        lines.append("")
    (into / "_Sidebar.md").write_text("\n".join(lines))
    (into / "_Footer.md").write_text(
        f"TheaBBS · Apache License 2.0 · published from commit `{head}`\n"
    )
    missing = {p for _, ps in SIDEBAR for p in ps} - set(PAGES.values())
    if missing:
        sys.exit(f"wiki: the sidebar names pages that are not made: {sorted(missing)}")


def check_names(folder: Path) -> None:
    if not FORBIDDEN.is_file():
        sys.exit(f"wiki: the list of forbidden names is missing: {FORBIDDEN}")
    patterns = [
        re.compile(line.strip(), re.IGNORECASE)
        for line in FORBIDDEN.read_text().splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    ]
    found = []
    for f in sorted(folder.glob("*.md")):
        for n, line in enumerate(f.read_text().splitlines(), 1):
            if any(p.search(line) for p in patterns):
                found.append(f"{f.name}:{n}")
        if any(p.search(f.name) for p in patterns):
            found.append(f"{f.name} (its name)")
    if found:
        sys.exit("wiki: forbidden name in " + ", ".join(found) + "; nothing published.")


def clone() -> None:
    if not (CLONE / ".git").is_dir():
        CLONE.parent.mkdir(parents=True, exist_ok=True)
        run("git", "-c", f"credential.helper={HELPER}", "clone", "-q", WIKI_URL, str(CLONE))
        run("git", "config", "credential.helper", HELPER, cwd=CLONE)
        run("git", "config", "user.name", NAME, cwd=CLONE)
        run("git", "config", "user.email", EMAIL, cwd=CLONE)
    run("git", "fetch", "-q", "origin", cwd=CLONE)


def remote_head() -> str:
    branch = run("git", "symbolic-ref", "--short", "refs/remotes/origin/HEAD", cwd=CLONE, check=False).strip()
    return run("git", "rev-parse", branch or "origin/master", cwd=CLONE).strip()


def publish() -> None:
    dirty = run("git", "status", "--porcelain", "--", "README.md", "CHANGELOG.md", "docs", "guides")
    if dirty:
        print("wiki: note: uncommitted changes in the docs are not published.")
    clone()
    head = remote_head()
    if STATE.is_file():
        if STATE.read_text().strip() != head:
            sys.exit(
                "wiki: the wiki was changed on the website since the last publish.\n"
                "wiki: run `scripts/wiki.py diff`, copy those edits into the files,\n"
                "wiki: commit, then `scripts/wiki.py accept` and publish again."
            )
    else:
        pages = run("git", "ls-tree", "--name-only", head, cwd=CLONE).split()
        if set(pages) - {"Home.md"}:
            sys.exit(
                "wiki: this is the first publish here, but the wiki already holds "
                f"pages ({', '.join(pages)}); look at them first."
            )
    run("git", "checkout", "-q", "-B", "publish", head, cwd=CLONE)
    for f in CLONE.glob("*.md"):
        f.unlink()
    build(CLONE)
    check_names(CLONE)
    run("git", "add", "-A", cwd=CLONE)
    if not run("git", "status", "--porcelain", cwd=CLONE).strip():
        print("wiki: already up to date.")
        STATE.write_text(head + "\n")
        return
    sha = run("git", "rev-parse", "--short", "HEAD").strip()
    run("git", "commit", "-q", "-m", f"Publish from TheaBBS {sha}", cwd=CLONE)
    branch = run("git", "symbolic-ref", "--short", "refs/remotes/origin/HEAD", cwd=CLONE, check=False).strip()
    run("git", "push", "-q", "origin", f"publish:{(branch or 'origin/master').split('/', 1)[1]}", cwd=CLONE)
    new = run("git", "rev-parse", "HEAD", cwd=CLONE).strip()
    STATE.write_text(new + "\n")
    print(f"wiki: published {len(PAGES)} pages from {sha}: https://github.com/{REPO}/wiki")


def main() -> None:
    os.chdir(ROOT)
    command = sys.argv[1] if len(sys.argv) > 1 else ""
    if command == "build" and len(sys.argv) == 3:
        out = Path(sys.argv[2])
        build(out)
        check_names(out)
        print(f"wiki: {len(PAGES)} pages written to {out}")
    elif command == "publish":
        publish()
    elif command == "diff":
        clone()
        if not STATE.is_file():
            sys.exit("wiki: nothing published from here yet.")
        print(run("git", "diff", STATE.read_text().strip(), remote_head(), cwd=CLONE) or "wiki: no edits on the website.")
    elif command == "accept":
        clone()
        STATE.write_text(remote_head() + "\n")
        print("wiki: the website's edits are taken as copied into the files.")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
