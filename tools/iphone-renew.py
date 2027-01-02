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

A newer Lyrivo can come by itself too: `setup --from FOLDER` names a folder where somebody lays each new version ready,
with `ios` and its engine, `crates/app/assets`, `tools`, and last of all `ready.json`:

    {"version": "1.2.3", "files": {"ios/Lyrivo/Info.plist": "its SHA-256", ...}}

It is taken only when everything belongs to the owner the folder had at `setup`, nobody else may write there, and every
file is in the list with the right sum. The old version stays until the new one is built and signed.

Everything is in ~/Library/Application Support/Lyrivo renewal, the log is ~/Library/Logs/Lyrivo renewal.log.
"""

import argparse
import datetime
import fcntl
import hashlib
import json
import os
import pathlib
import plistlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time


def setting(project, name):
    """What the app's settings say there, or `None`."""
    try:
        found = re.search(rf"^{name} *= *(\S+)", (project / "ios/Lyrivo/Settings.xcconfig").read_text(), re.M)
    except OSError:
        return None
    return found[1] if found else None


def name_of_the_app(project=pathlib.Path(__file__).resolve().parent.parent):
    """The bundle identifier. Whoever builds Lyrivo with an Apple ID of their own has another one."""
    return setting(project, "PRODUCT_BUNDLE_IDENTIFIER") or "io.github.bardiat94.lyrivo"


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
APP_THERE = "Build/Products/Release-iphoneos/Lyrivo.app"
BUILT = BUILD / APP_THERE
# A newer version, until it is built and signed.
NEW = PLACE / "app.part"
NEW_BUILD = PLACE / "build.part.noindex"
READY = "ready.json"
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


# ---- a newer version


def version_of(project):
    return setting(project, "MARKETING_VERSION")


def number(version):
    """To compare by: 0.10 is newer than 0.9."""
    return tuple(int(n) for n in version.split("."))


def good(path, owner):
    """Refuses what somebody else could have put there or changed."""
    s = path.lstat()
    if s.st_uid != owner:
        raise Trouble(f"{path} belongs to somebody else than the folder did at setup.")
    if s.st_mode & 0o022:
        raise Trouble(f"Others may write to {path}.")
    if not (stat.S_ISDIR(s.st_mode) or stat.S_ISREG(s.st_mode)):
        raise Trouble(f"{path} is neither a file nor a folder.")
    return stat.S_ISDIR(s.st_mode)


def files_in(folder, owner):
    """All files below it, by their names from there. What Xcode keeps for each user of a Mac is left out: it is not used."""
    if not good(folder, owner):
        raise Trouble(f"{folder} is not a folder.")
    all, to_see = set(), [folder]
    while to_see:
        for path in to_see.pop().iterdir():
            name = path.relative_to(folder).as_posix()
            if path.name == "xcuserdata" and name.startswith("ios/Lyrivo.xcodeproj/"):
                continue
            if good(path, owner):
                to_see.append(path)
            else:
                all.add(name)
    return all


def laid_ready(folder, owner):
    """The version that lies there and its files with their sums; `None` where nothing is ready."""
    file = folder / READY
    if not file.is_symlink() and not file.exists():
        return None
    good(folder, owner)
    if good(file, owner):
        raise Trouble(f"{file} is not a file.")
    try:
        said = json.loads(file.read_text())
        version, files = said["version"], said["files"]
        number(version), files.items()
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        raise Trouble(f"{file} cannot be read.")
    return version, files


def fetch(folder, owner, files, to):
    """Copies what is in the list. The sums are of what was copied, so nothing can change in between."""
    there = files_in(folder, owner) - {READY}
    if there != set(files):
        raise Trouble(f"In {folder} something is missing or too much: {sorted(there ^ set(files))[0]}")
    shutil.rmtree(to, ignore_errors=True)
    for name in sorted(there):
        raw = (folder / name).read_bytes()
        if hashlib.sha256(raw).hexdigest() != files[name]:
            raise Trouble(f"{folder / name} is not as {READY} says.")
        new = to / name
        new.parent.mkdir(parents=True, exist_ok=True)
        new.write_bytes(raw)
        new.chmod(0o755 if (folder / name).stat().st_mode & 0o100 else 0o644)


def update(force=False):
    """Builds a newer version, if one is laid ready, and puts it in the place of the old one. If anything fails the old one stays."""
    s = state()
    if "from" not in s:
        return
    folder, owner = pathlib.Path(s["from"]), s["owner"]
    ready = laid_ready(folder, owner)
    mine = version_of(PROJECT)
    if not ready or mine and number(ready[0]) <= number(mine):
        return keep(refused=None)
    version, files = ready
    failed = s.get("unbuilt") or {}
    if not force and failed.get("version") == version and time.time() - failed["at"] < REST:
        return
    try:
        fetch(folder, owner, files, NEW)
        if version_of(NEW) != version:
            raise Trouble(f"In {folder} lies another version than {READY} says.")
        if name_of_the_app(NEW) != APP:
            raise Trouble(f"What lies in {folder} is another app than the one on the iPhone.")
        shutil.rmtree(NEW_BUILD, ignore_errors=True)
        try:
            build(s["team"], NEW, NEW_BUILD)
        except Trouble as e:
            keep(unbuilt={"version": version, "at": time.time()})
            raise Trouble(f"Lyrivo {version} could not be built, the old one stays. {e}")
        put(NEW, PROJECT)
        put(NEW_BUILD, BUILD)
    finally:
        shutil.rmtree(NEW, ignore_errors=True)
        shutil.rmtree(NEW_BUILD, ignore_errors=True)
    keep(refused=None, unbuilt=None)
    say(f"Lyrivo {version} is built.")


def put(new, place):
    """In the place of the old one, which comes back if that fails."""
    old = place.with_name("old " + place.name)
    shutil.rmtree(old, ignore_errors=True)
    if place.exists():
        place.rename(old)
    try:
        new.rename(place)
    except OSError:
        if old.exists():
            old.rename(place)
        raise
    shutil.rmtree(old, ignore_errors=True)


def update_if_it_can(force=False):
    """What is wrong with a newer version is no reason not to renew the old one."""
    try:
        update(force)
    except (Trouble, OSError) as e:
        if state().get("refused") != str(e):
            say(str(e))
            keep(refused=str(e))


def waits():
    """A newer version is built that is not on the iPhone yet."""
    there = state().get("version")
    return there is not None and version_of(PROJECT) != there


# ---- the work


def build(team, project=PROJECT, into=BUILD):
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
            "xcodebuild", "-project", project / "ios/Lyrivo.xcodeproj", "-scheme", "Lyrivo", "-configuration", "Release",
            "-destination", "generic/platform=iOS", "-derivedDataPath", into, "-allowProvisioningUpdates",
            f"DEVELOPMENT_TEAM={team}", "build", wait=1800,
        )
        done = code == 0 and ends(into / APP_THERE) > before + SOON
    finally:
        for file, to in moved:
            if done:
                to.unlink()
            elif not file.exists():
                shutil.move(str(to), str(file))
    if done:
        return
    (PLACE / "xcode.log").write_text(words)
    if project == PROJECT:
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
    if not force and left > SOON and not waits():
        return
    find = lambda: next((p for p in iphones() if p["id"] == s["phone"] and p["near"]), None)
    phone = find()
    if not phone:
        time.sleep(JOINING)
        phone = find()
    if not phone:
        raise Trouble("This Mac does not reach the iPhone. Connect the Mac to the iPhone's hotspot, or use the cable.")
    if not force and left > NOW and runs(s["phone"]):
        return keep(open=time.time())
    if s.get("open"):
        keep(open=0)
    # One that did not get to a locked iPhone is still good.
    if force or ends() < time.time() + SOON:
        if not force and time.time() - s.get("failed", 0) < REST:
            return
        build(s["team"])
    install(s["phone"])
    keep(ends=ends(), failed=0, told=0, why=None, open=0, version=version_of(PROJECT))
    say(f"Lyrivo {version_of(PROJECT) or ''} on {phone['name']} opens until {day(ends())}.")


def look():
    """What macOS starts every half hour."""
    update_if_it_can()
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


def setup(wanted, source):
    here = pathlib.Path(__file__).resolve().parent.parent
    folder = owner = ready = None
    if source:
        folder = pathlib.Path(source).expanduser().resolve()
        if not folder.is_dir():
            raise Trouble(f"{folder} is not a folder.")
        owner = folder.stat().st_uid
        ready = laid_ready(folder, owner)
        if here == folder and not ready:
            raise Trouble(f"Nothing is ready in {folder}: {READY} is missing.")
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
        if here == folder:
            fetch(folder, owner, ready[1], NEW)
        else:
            shutil.rmtree(NEW, ignore_errors=True)
            shutil.copytree(here / "ios", NEW / "ios", symlinks=True, ignore=shutil.ignore_patterns("build*", "iphonesimulator", "xcuserdata"))
            shutil.copytree(here / "crates/app/assets", NEW / "crates/app/assets")
            (NEW / "tools").mkdir()
            shutil.copy2(__file__, NEW / "tools/iphone-renew.py")
        put(NEW, PROJECT)
    keep(team=ours, phone=phones[0]["id"])
    if folder:
        keep(**{"from": str(folder), "owner": owner, "refused": None, "unbuilt": None})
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
    if s.get("version"):
        print(f"On the iPhone is Lyrivo {s['version']}.")
    if waits():
        why = "that Lyrivo is closed on the iPhone" if s.get("open") else s.get("why") or "the next look, within half an hour"
        print(f"Lyrivo {version_of(PROJECT)} is built and waits for: {why}")
    if s.get("from"):
        print(f"Newer versions come from {s['from']}.")
        if s.get("refused"):
            print(f"What lies there is not taken: {s['refused']}")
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
    p.add_argument("--from", dest="source", metavar="FOLDER", help="with setup: newer versions are laid ready there, and taken by themselves")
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
            {"setup": lambda: setup(a.iphone, a.source), "run": lambda: (update_if_it_can(force=True), renew(force=True)), "look": look, "remove": remove}[a.what]()
    except Trouble as e:
        sys.exit(str(e))


if __name__ == "__main__":
    main()
