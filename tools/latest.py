#!/usr/bin/env python3
"""Writes packaging/latest.json, which every Lyrivo reads once a day from the branch `main`.

    tools/latest.py release    the version in Cargo.toml is out: tells everybody who has an older one. Only after the
                               releases for the computers and for Android are public, as their pages are linked.
    tools/latest.py rules      crates/ytm/rules is newer, and committed: everybody gets it without a new version.
                               `--since 0.6.0` where only that version and later ones understand it.

Then commit packaging/latest.json and push.
"""
import json, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FILE = ROOT / "packaging/latest.json"
RULES = "crates/ytm/rules"
# The first version that fetches rules.
FIRST = "0.5.0"


def git(*words):
    return subprocess.run(["git", "-C", ROOT, *words], check=True, capture_output=True, text=True).stdout.strip()


def main(args):
    now = json.loads(FILE.read_text())
    if args[:1] == ["release"]:
        now["version"] = re.search(r'^version = "([\d.]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
        now["android"] = re.search(r'versionName = "([\d.]+)"', (ROOT / "android/app/build.gradle.kts").read_text())[1]
    elif args[:1] == ["rules"]:
        if git("status", "--porcelain", "--", RULES):
            sys.exit(f"{RULES} has changes that are not committed.")
        version = json.loads((ROOT / RULES / "rules.json").read_text())["version"]
        if version <= now.get("rules", {}).get("version", 0):
            sys.exit(f"The version in rules.json has to be larger than {version}, or nobody takes it.")
        since = args[args.index("--since") + 1] if "--since" in args else now.get("rules", {}).get("since", FIRST)
        now["rules"] = {"version": version, "commit": git("log", "-1", "--format=%H", "--", RULES), "since": since}
    else:
        sys.exit(__doc__)
    FILE.write_text(json.dumps(now, indent=2) + "\n")
    print(FILE.read_text(), end="")


main(sys.argv[1:])
