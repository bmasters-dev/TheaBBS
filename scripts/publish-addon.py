#!/usr/bin/env python3
"""Publishes one of TheaBBS's own add-ons (D-120) on GitHub.

    python3 -I scripts/publish-addon.py <name>

Builds addons/<name>, packs it as <name>-<date>.theaaddon with thea-admin, and
puts it on the one GitHub release that holds every add-on: tag `addons`,
"TheaBBS add-ons". An older file of the same add-on is taken off, so the
release always has each add-on's newest date. Its description lists them.

One release for all of them, not one each: the programs' Check for updates
reads GitHub's newest releases, and a release per add-on would push TheaBBS's
own versions off that list.

main must be clean and pushed, so what is published is what is on GitHub.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from pathlib import Path

REPO = "bmasters-dev/TheaBBS"
TAG = "addons"
TITLE = "TheaBBS add-ons"
ROOT = Path(__file__).resolve().parent.parent


def die(text):
    sys.exit(f"publish-addon: {text}")


def run(*args, cwd=ROOT, env=None):
    done = subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True)
    if done.returncode != 0:
        die(f"{' '.join(args)} failed:\n{done.stdout}{done.stderr}")
    return done.stdout.strip()


def token():
    out = subprocess.run(
        ["git", "credential", "fill"],
        input="protocol=https\nhost=github.com\n\n",
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    for line in out.splitlines():
        if line.startswith("password="):
            return line[len("password="):]
    die("no GitHub token from the git credential helper")


def api(method, url, tok, data=None, kind="application/json"):
    body = None
    if data is not None:
        body = data if isinstance(data, bytes) else json.dumps(data).encode()
    req = urllib.request.Request(
        url,
        data=body,
        method=method,
        headers={
            "Authorization": f"Bearer {tok}",
            "Accept": "application/vnd.github+json",
            "Content-Type": kind,
            "User-Agent": "theabbs-publish-addon",
        },
    )
    try:
        with urllib.request.urlopen(req) as r:
            text = r.read()
            return json.loads(text) if text else None
    except urllib.error.HTTPError as e:
        if e.code == 404 and method == "GET":
            return None
        die(f"GitHub said {e.code} to {method} {url}: {e.read()[:300]!r}")


def manifest(folder):
    text = (folder / "addon.toml").read_text()
    def field(key):
        m = re.search(rf'^{key}\s*=\s*"([^"]*)"', text, re.M)
        return m.group(1) if m else None
    return field("title"), field("version"), field("about")


def main():
    if len(sys.argv) != 2:
        die("usage: python3 -I scripts/publish-addon.py <name>")
    name = sys.argv[1]
    folder = ROOT / "addons" / name
    if not re.fullmatch(r"[a-z][a-z0-9_]*", name) or not (folder / "addon.toml").is_file():
        die(f"no add-on project addons/{name}")
    if not (folder / "README.md").is_file():
        die(f"addons/{name}/README.md is missing: every add-on has its documentation")
    title, version, _ = manifest(folder)
    if not version or not re.fullmatch(r"20\d\d\.\d{1,2}\.\d{1,2}", version):
        die(f"addons/{name}/addon.toml: version {version!r} is not a release date like 2026.12.18")

    if run("git", "branch", "--show-current") != "main":
        die("not on main")
    if run("git", "status", "--porcelain"):
        die("uncommitted changes")
    run("git", "fetch", "-q", "origin", "main")
    if run("git", "rev-parse", "HEAD") != run("git", "rev-parse", "origin/main"):
        die("main is not the same as on GitHub: push first")

    print(f"== building {title} {version}")
    env = {k: v for k, v in os.environ.items() if k not in ("CARGO_TARGET_DIR", "RUSTFLAGS")}
    run("cargo", "build", "--release", "--locked", "--quiet", "-p", name, cwd=ROOT / "addons", env=env)
    run("cargo", "build", "--locked", "--quiet", "-p", "thea-admin", env=env)
    admin = ROOT / "target" / "debug" / "thea-admin"
    with tempfile.TemporaryDirectory() as tmp:
        print(run(str(admin), "addon", "pack", str(folder), cwd=tmp))
        packed = Path(tmp) / f"{name}-{version}.theaaddon"
        if not packed.is_file():
            die(f"thea-admin did not make {packed.name}")
        data = packed.read_bytes()
        sha = hashlib.sha256(data).hexdigest()

        tok = token()
        base = f"https://api.github.com/repos/{REPO}"
        rel = api("GET", f"{base}/releases/tags/{TAG}", tok)
        if rel is None:
            rel = api("POST", f"{base}/releases", tok, {
                "tag_name": TAG,
                "target_commitish": "main",
                "name": TITLE,
                "body": "Ready-built TheaBBS add-ons.",
                "prerelease": True,
                "make_latest": "false",
            })
        for a in rel.get("assets", []):
            if re.fullmatch(rf"{name}-[0-9.]+\.theaaddon(\.sha256)?", a["name"]):
                api("DELETE", f"{base}/releases/assets/{a['id']}", tok)
        upload = rel["upload_url"].split("{")[0]
        for file, content, kind in [
            (packed.name, data, "application/octet-stream"),
            (f"{packed.name}.sha256", f"{sha}  {packed.name}\n".encode(), "text/plain"),
        ]:
            api("POST", f"{upload}?name={file}", tok, content, kind)

        # The description: every add-on on the release, with its date.
        rel = api("GET", f"{base}/releases/{rel['id']}", tok)
        rows = []
        for a in sorted(rel["assets"], key=lambda a: a["name"]):
            m = re.fullmatch(r"([a-z][a-z0-9_]*)-(\d{4})\.(\d{1,2})\.(\d{1,2})\.theaaddon", a["name"])
            if not m:
                continue
            t, _, about = manifest(ROOT / "addons" / m.group(1)) if (ROOT / "addons" / m.group(1) / "addon.toml").is_file() else (m.group(1), None, "")
            date = f"{m.group(2)}-{int(m.group(3)):02}-{int(m.group(4)):02}"
            rows.append(
                f"| [{t}](https://github.com/{REPO}/tree/main/addons/{m.group(1)}) | {date} | {about} |"
            )
        body = (
            "Ready-built add-ons made by TheaBBS for any board (D-120). Each is known by its "
            "release date; a newer file replaces the older one here.\n\n"
            "**To install:** download the `.theaaddon` file, then `thea-admin addon install <file>`, "
            "`thea-admin addon grant <name>` and `thea-admin addon on <name>`. Each add-on's page "
            "says what it asks for, how to put it on a screen, and its settings.\n\n"
            "| Add-on | Released | What it does |\n|---|---|---|\n" + "\n".join(rows) + "\n"
        )
        api("PATCH", f"{base}/releases/{rel['id']}", tok, {"body": body, "name": TITLE})
        print(f"== published {packed.name} on {rel['html_url']}")


main()
