#!/usr/bin/env python3
"""Keeps Lyrivo on an iPhone alive with a free Apple ID, from a Mac with Xcode 27.

Apple lets such an app open for 7 days after it was signed. This signs it again with Xcode a few days before that
and puts it over the old one: songs, settings and the sign-in stay. The Apple ID stays in Xcode. The Mac reaches the
iPhone through the same Wi-Fi, through the iPhone's own hotspot, or with the cable.

    tools/iphone-renew.py setup      copies the app's project to a lasting place, does it once, and from then on by itself
    tools/iphone-renew.py status     how long the app on the iPhone still opens
    tools/iphone-renew.py run        does it now
    tools/iphone-renew.py remove     no longer by itself; the app stays on the iPhone

Once before `setup`: `ios/Lyrivo.xcodeproj` was opened in Xcode, the Apple ID chosen as its team, and the app started on
the iPhone with a cable. That pairs the two (Xcode, Open Developer Tool, Device Hub shows it). After an update of iOS
they may have to be paired again.
`ios/engine` has to be built (`tools/ios-engine.sh`, `tools/ios-screens.sh`).

Everything is in ~/Library/Application Support/Lyrivo renewal, the log is ~/Library/Logs/Lyrivo renewal.log.
"""

import argparse
import datetime
import fcntl
import json
import os
import pathlib
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import time


def name_of_the_app():
    """The bundle identifier. Whoever builds Lyrivo with an Apple ID of their own has another one."""
    file = pathlib.Path(__file__).resolve().parent.parent / "ios/Lyrivo/Settings.xcconfig"
    found = re.search(r"^PRODUCT_BUNDLE_IDENTIFIER *= *(\S+)", file.read_text(), re.M) if file.exists() else None
    return found[1] if found else "io.github.bardiat94.lyrivo"


APP = name_of_the_app()
LABEL = APP + ".renewal"
DAY = 24 * 3600
# From here on it is tried, but not while Lyrivo runs: putting a new one there stops the music.
SOON = 4 * DAY
# From here on it is done in any case.
NOW = 2 * DAY
# And from here on somebody has to hear that it does not work.
LATE = 1.5 * DAY
# After Xcode failed Apple is not asked again at every look.
REST = 3 * 3600
# Seconds until an iPhone is found on a network the Mac has only just joined.
JOINING = 20

HOME = pathlib.Path.home()
PLACE = HOME / "Library/Application Support/Lyrivo renewal"
PROJECT = PLACE / "app"
STATE = PLACE / "state.json"
LOG = HOME / "Library/Logs/Lyrivo renewal.log"
AGENT = HOME / "Library/LaunchAgents" / (LABEL + ".plist")
# `.noindex`: else Spotlight finds a second Lyrivo here.
BUILD = PLACE / "build.noindex"
BUILT = BUILD / "Build/Products/Release-iphoneos/Lyrivo.app"
PROFILES = [HOME / "Library/Developer/Xcode/UserData/Provisioning Profiles", HOME / "Library/MobileDevice/Provisioning Profiles"]


class Trouble(Exception):
    """Said to the person as it is."""


def say(text):
    LOG.parent.mkdir(parents=True, exist_ok=True)
    with LOG.open("a", encoding="utf-8") as f:
        f.write(time.strftime("%Y-%m-%d %H:%M ") + text + "\n")
    if sys.stdout.isatty():
        print(text)


def call(*words, wait=120):
    try:
        r = subprocess.run([str(w) for w in words], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace", timeout=wait)
        return r.returncode, r.stdout
    except subprocess.TimeoutExpired:
        return 1, f"{words[0]} did not end within {wait} seconds"
    except FileNotFoundError:
        raise Trouble(f"{words[0]} is missing. Is Xcode installed?")


def devicectl(*words, wait=120):
    """The answer as Apple's tool writes it for programs; `None` and its words where it failed."""
    with tempfile.TemporaryDirectory() as d:
        file = pathlib.Path(d) / "answer.json"
        code, words = call("xcrun", "devicectl", *words, "--json-output", file, wait=wait)
        try:
            return (json.loads(file.read_text())["result"] if code == 0 else None), words
        except (OSError, ValueError, KeyError):
            return None, words


# ---- what is kept


def state():
    try:
        return json.loads(STATE.read_text())
    except (OSError, ValueError):
        return {}


def keep(**new):
    all = {**state(), **new}
    part = STATE.with_suffix(".part")
    part.write_text(json.dumps(all, indent=1))
    part.replace(STATE)


# ---- signatures


def profile(file):
    """Whom a signature's profile is for: app, team and when it ends."""
    try:
        raw = file.read_bytes()
        p = plistlib.loads(raw[raw.index(b"<?xml") : raw.index(b"</plist>") + 8])
        team, app = p["Entitlements"]["application-identifier"].split(".", 1)
        ends = p["ExpirationDate"].replace(tzinfo=datetime.timezone.utc).timestamp()
        return {"app": app, "team": team, "ends": ends}
    except (OSError, ValueError, KeyError, plistlib.InvalidFileException):
        return None


def profiles():
    """Those Xcode keeps for Lyrivo, the one that ends last first."""
    all = [(f, profile(f)) for d in PROFILES if d.is_dir() for f in d.glob("*.mobileprovision")]
    return sorted(((f, p) for f, p in all if p and p["app"] == APP), key=lambda x: -x[1]["ends"])


def team(project):
    """The one that was chosen in Xcode."""
    for _, p in profiles():
        return p["team"]
    found = re.search(r"DEVELOPMENT_TEAM = \"?([A-Z0-9]{10})", (project / "ios/Lyrivo.xcodeproj/project.pbxproj").read_text())
    if found:
        return found[1]
    raise Trouble("No team is known yet. Open ios/Lyrivo.xcodeproj in Xcode, choose your Apple ID under Signing & Capabilities, and press Run once.")


def ends(built=BUILT):
    p = profile(built / "embedded.mobileprovision")
    return p["ends"] if p else 0


def day(t):
    return time.strftime("%A %Y-%m-%d %H:%M", time.localtime(t))


# ---- the iPhone


def iphones():
    answer, words = devicectl("list", "devices")
    if answer is None:
        raise Trouble("Xcode does not list its devices: " + words.strip()[-300:])
    all = []
    for d in answer.get("devices", []):
        # As Xcode 27 has it. Simulators are in the list too, and say that they are paired iPhones.
        p = d.get("properties", {})
        kind, line = p.get("hardware", {}), p.get("connection", {})
        if kind.get("productFamily") == "iPhone" and kind.get("fidelity") == "physical" and line.get("pairingState") == "paired":
            all.append({"id": d["identifier"], "name": p.get("state", {}).get("name", "iPhone"), "near": line.get("state") != "unavailable"})
    return all


def runs(phone):
    """Whether Lyrivo is open or in the background there. Yes, too, where nobody can say."""
    answer, _ = devicectl("device", "info", "processes", "--device", phone)
    if answer is None:
        return True
    return any("/Lyrivo.app/" in p.get("executable", "") for p in answer.get("runningProcesses", []))


# ---- the work


def build(team):
    """Signs anew. Xcode takes the old profile as long as it is good, so it is put aside first."""
    aside = PLACE / "aside"
    aside.mkdir(exist_ok=True)
    moved = []
    for k, (file, _) in enumerate(profiles()):
        to = aside / f"{k} {file.name}"
        shutil.move(str(file), str(to))
        moved.append((file, to))
    before = time.time()
    done = False
    try:
        code, words = call(
            "xcodebuild", "-project", PROJECT / "ios/Lyrivo.xcodeproj", "-scheme", "Lyrivo", "-configuration", "Release",
            "-destination", "generic/platform=iOS", "-derivedDataPath", BUILD, "-allowProvisioningUpdates",
            f"DEVELOPMENT_TEAM={team}", "build", wait=1800,
        )
        done = code == 0 and ends() > before + SOON
    finally:
        for file, to in moved:
            if done:
                to.unlink()
            elif not file.exists():
                shutil.move(str(to), str(file))
    if done:
        return
    (PLACE / "xcode.log").write_text(words)
    keep(failed=time.time())
    if "No Accounts" in words or "Invalid credentials" in words or "session has expired" in words:
        raise Trouble("Xcode is not signed in to the Apple ID any more. Open Xcode, Settings, Accounts, and sign in again.")
    if code == 0:
        raise Trouble("Xcode built the app, but with a signature that ends too soon.")
    errors = [l.strip() for l in words.splitlines() if "error:" in l]
    raise Trouble("Xcode could not build the app: " + (errors[0] if errors else "see xcode.log")[:300])


def install(phone):
    answer, words = devicectl("device", "install", "app", "--device", phone, BUILT, wait=600)
    if answer is not None:
        return
    if "4016" in words or "locked" in words.lower():
        raise Trouble("The iPhone is locked. It is tried again.")
    raise Trouble("The app did not get to the iPhone: " + (words.strip().splitlines() or ["no answer"])[-1][:300])


def renew(force=False):
    """One look: does it have to be done, can it be done, and then does it."""
    s = state()
    if "phone" not in s:
        raise Trouble("Not set up yet: tools/iphone-renew.py setup")
    left = s.get("ends", 0) - time.time()
    if not force and left > SOON:
        return
    find = lambda: next((p for p in iphones() if p["id"] == s["phone"] and p["near"]), None)
    phone = find()
    if not phone:
        time.sleep(JOINING)
        phone = find()
    if not phone:
        raise Trouble("This Mac does not reach the iPhone. Connect the Mac to the iPhone's hotspot, or use the cable.")
    if not force and left > NOW and runs(s["phone"]):
        return
    # One that did not get to a locked iPhone is still good.
    if force or ends() < time.time() + SOON:
        if not force and time.time() - s.get("failed", 0) < REST:
            return
        build(s["team"])
    install(s["phone"])
    keep(ends=ends(), failed=0, told=0, why=None)
    say(f"Lyrivo on {phone['name']} opens until {day(ends())}.")


def look():
    """What macOS starts every half hour."""
    try:
        renew()
    except Trouble as e:
        s = state()
        # The same words every half hour help nobody.
        if s.get("why") != str(e) or time.time() - s.get("said", 0) > DAY:
            say(str(e))
            keep(why=str(e), said=time.time())
        left = s.get("ends", 0) - time.time()
        if left < LATE and time.time() - s.get("told", 0) > DAY / 2:
            keep(told=time.time())
            when = f"Lyrivo on the iPhone opens only until {day(s['ends'])}." if left > 0 else "Lyrivo on the iPhone does not open any more."
            text = json.dumps(f"{when} {e}", ensure_ascii=False)
            call("osascript", "-e", f'display notification {text} with title "Lyrivo"')


def setup(wanted):
    here = pathlib.Path(__file__).resolve().parent.parent
    for part in ["ios/engine/iphoneos/liblyrivo_engine.a", "ios/engine/iphoneos/Screens.framework", "crates/app/assets"]:
        if not (here / part).exists():
            raise Trouble(f"{part} is missing beside this script's folder.")
    ours = team(here)
    phones = [p for p in iphones() if wanted in (None, p["name"], p["id"])]
    if len(phones) != 1:
        names = ", ".join(p["name"] for p in phones)
        raise Trouble(f"Which iPhone? Name one with --iphone: {names}" if phones else "Xcode knows no such iPhone. Connect it with the cable, unlock it, and trust this Mac.")
    PLACE.mkdir(parents=True, exist_ok=True)
    if here != PROJECT:
        new = PLACE / "app.part"
        shutil.rmtree(new, ignore_errors=True)
        shutil.copytree(here / "ios", new / "ios", symlinks=True, ignore=shutil.ignore_patterns("build*", "iphonesimulator", "xcuserdata"))
        shutil.copytree(here / "crates/app/assets", new / "crates/app/assets")
        (new / "tools").mkdir()
        shutil.copy2(__file__, new / "tools/iphone-renew.py")
        shutil.rmtree(PROJECT, ignore_errors=True)
        new.rename(PROJECT)
    keep(team=ours, phone=phones[0]["id"])
    print("Signing the app and putting it on the iPhone. It takes a few minutes; keep the iPhone unlocked.\nIf macOS asks whether codesign may use a key: type this Mac's password and press Always Allow.")
    renew(force=True)
    AGENT.parent.mkdir(parents=True, exist_ok=True)
    # Times of the clock, not an interval: what was slept through is made up for when the Mac wakes.
    agent = {
        "Label": LABEL,
        "ProgramArguments": ["/usr/bin/python3", str(PROJECT / "tools/iphone-renew.py"), "look"],
        "StartCalendarInterval": [{"Minute": 7}, {"Minute": 37}],
        # Written anew with each network the Mac joins: it may be with the iPhone only for minutes.
        "WatchPaths": ["/var/run/resolv.conf"],
        "ProcessType": "Background",
    }
    AGENT.write_bytes(plistlib.dumps(agent))
    home = f"gui/{os.getuid()}"
    call("launchctl", "bootout", f"{home}/{LABEL}")
    code, words = call("launchctl", "bootstrap", home, AGENT)
    if code:
        raise Trouble("macOS does not start it by itself: " + words.strip())
    print("Done. From now on it happens by itself, whenever this Mac is awake and reaches the iPhone: on the same Wi-Fi, on its hotspot, or with the cable.")


def status():
    s = state()
    if not s:
        return print("Not set up.")
    print(f"The app opens until {day(s['ends'])}." if s.get("ends") else "It was never put on the iPhone from here.")
    print("It is renewed by itself." if AGENT.exists() else "It is not renewed by itself.")
    if s.get("why") and s.get("said", 0) > s.get("ends", 0) - 7 * DAY:
        print(f"Last trouble, {day(s['said'])}: {s['why']}")


def remove():
    call("launchctl", "bootout", f"gui/{os.getuid()}/{LABEL}")
    AGENT.unlink(missing_ok=True)
    shutil.rmtree(PLACE, ignore_errors=True)
    print("Removed. The app stays on the iPhone and opens until its 7 days are over.")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("what", choices=["setup", "run", "look", "status", "remove"], metavar="setup | run | status | remove")
    p.add_argument("--iphone", help="its name, where Xcode knows several")
    a = p.parse_args()
    try:
        if a.what == "status":
            return status()
        PLACE.mkdir(parents=True, exist_ok=True)
        with (PLACE / "lock").open("w") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise Trouble("It is at work already.")
            {"setup": lambda: setup(a.iphone), "run": lambda: renew(force=True), "look": look, "remove": remove}[a.what]()
    except Trouble as e:
        sys.exit(str(e))


if __name__ == "__main__":
    main()
