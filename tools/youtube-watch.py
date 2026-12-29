#!/usr/bin/env python3
"""Compares crates/ytm/rules with what yt-dlp and Aeri use today.

    tools/youtube-watch.py          what differs, and their latest changes
    tools/youtube-watch.py --take   also download the newest solver into the rules

Reads public files on GitHub only. Nothing of theirs is run.
"""
import hashlib, json, re, sys, urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

RULES = Path(__file__).resolve().parent.parent / "crates/ytm/rules"
RAW = "https://raw.githubusercontent.com"
API = "https://api.github.com/repos"
SOLVER = {"yt.solver.core.js": "solver.core.js", "yt.solver.lib.min.js": "solver.lib.js"}


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "rules-check"}), timeout=20) as r:
        return r.read()


def block(source, start):
    """The text of one client in yt-dlp's table, from its name to the next one."""
    i = source.find(f"'{start}': {{")
    return source[i : source.find("\n    },", i)] if i >= 0 else ""


def version(text):
    m = re.search(r"'clientVersion': '([^']+)'", text)
    return m.group(1) if m else "not found"


def constant(source, pattern):
    m = re.search(pattern, source)
    return m.group(1) if m else "not found"


def commits(repo, path, since):
    found = json.loads(get(f"{API}/{repo}/commits?path={path}&since={since}T00:00:00Z&per_page=10"))
    return [f"  {c['commit']['author']['date'][:10]} {c['commit']['message'].splitlines()[0][:100]}" for c in found]


def main():
    ours = json.loads((RULES / "rules.json").read_text())
    v = str(ours["version"])
    since = f"{v[:4]}-{v[4:6]}-{v[6:]}"
    with ThreadPoolExecutor() as pool:
        base = pool.submit(get, f"{RAW}/yt-dlp/yt-dlp/master/yt_dlp/extractor/youtube/_base.py")
        inner = pool.submit(get, f"{RAW}/grapedjuice/aeri/main/src/innertube.rs")
        web = pool.submit(get, f"{RAW}/grapedjuice/aeri/main/src/webmusic.rs")
        ejs = pool.submit(get, f"{API}/yt-dlp/ejs/releases/latest")
        logs = {
            f"yt-dlp since {since}": pool.submit(commits, "yt-dlp/yt-dlp", "yt_dlp/extractor/youtube", since),
            f"Aeri, streams, since {since}": pool.submit(commits, "grapedjuice/aeri", "src/innertube.rs", since),
            f"Aeri, Premium, since {since}": pool.submit(commits, "grapedjuice/aeri", "src/webmusic.rs", since),
            f"Aeri, solver, since {since}": pool.submit(commits, "grapedjuice/aeri", "src/jsc.rs", since),
        }
        base, inner, web = (f.result().decode() for f in (base, inner, web))
        ejs = json.loads(ejs.result())

        rows = [
            ("solver", ours["ejs"], ejs["tag_name"], "-"),
            ("visionos", ours["visionos"]["version"], version(block(base, "visionos")), constant(inner, r'VISIONOS: Client = .*?version: "([^"]+)"')),
            ("music", ours["music"]["version"], version(block(base, "web_music")), constant(web, r'VERSION: &str = "([^"]+)"')),
        ]
        print(f"{'':10}{'ours':22}{'yt-dlp':22}Aeri")
        for name, a, b, c in rows:
            print(f"{name:10}{a:22}{b:22}{c}{'' if a in (b, c) else '   <- look at this'}")
        for title, log in logs.items():
            print(f"\n{title}:", *(log.result() or ["  nothing"]), sep="\n")

    if "--take" in sys.argv:
        assets = {a["name"]: a for a in ejs["assets"]}
        files = {}
        for theirs, name in SOLVER.items():
            a = assets[theirs]
            data = get(a["browser_download_url"])
            digest = "sha256:" + hashlib.sha256(data).hexdigest()
            if a.get("digest") != digest:
                sys.exit(f"{theirs}: the checksum does not match GitHub's; nothing was changed")
            files[name] = data
        for name, data in files.items():
            (RULES / name).write_bytes(data)
        print(f"\nTook solver {ejs['tag_name']}. Set \"ejs\" and \"version\" in rules.json, then run: cargo run -p probe -- solver")


main()
