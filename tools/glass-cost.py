#!/usr/bin/env python3
"""What the glass costs on this computer: a table for Off, Some and A lot, at rest, with a
song's line moving, and while scrolling. Linux only.

    cargo build --release -p lyrivo --features demo
    tools/glass-cost.py [SECONDS] [COMPOSITOR]

Opens Lyrivo's window nine times over the whole screen; keep it in sight and leave the mouse
alone. COMPOSITOR (niri) is measured too: it has to put every new picture on the screen.
"""
import glob, json, os, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = os.path.join(ROOT, "target/release/lyrivo")
SECONDS = float(sys.argv[1]) if len(sys.argv) > 1 else 5
OTHER = sys.argv[2] if len(sys.argv) > 2 else "niri"
WARM = 2
GLASS = ["off", "some", "lot"]
CASES = [("at rest", []), ("song", ["--play"]), ("scrolling", ["--play", "--scroll"])]


def used(pid):
    """Seconds of processor and of graphics card."""
    cpu = 0
    for t in glob.glob(f"/proc/{pid}/task/*/schedstat"):
        try:
            cpu += int(open(t).read().split()[0])
        except OSError:
            pass
    gpu = {}
    for f in glob.glob(f"/proc/{pid}/fdinfo/*"):
        try:
            d = dict(l.split(":", 1) for l in open(f).read().splitlines() if ":" in l)
        except OSError:
            continue
        if "drm-engine-render" in d:
            gpu[d["drm-client-id"]] = int(d["drm-engine-render"].split()[0])
    return cpu / 1e9, sum(gpu.values()) / 1e9


def supply():
    for f in glob.glob("/sys/class/power_supply/A*/online"):
        return "plugged in" if open(f).read().strip() == "1" else "on battery"
    return "unknown"


def during(pid, seconds):
    """Percent of processor and card for `pid`, and the card's average clock in MHz: a
    slow clock makes the same work a larger share."""
    a, clocks, end = used(pid), [], time.time() + seconds
    while time.time() < end:
        for f in glob.glob("/sys/class/drm/card*/gt/gt0/rps_act_freq_mhz"):
            clocks.append(int(open(f).read()))
        time.sleep(0.05)
    b = used(pid)
    return [(y - x) / seconds * 100 for x, y in zip(a, b)] + [sum(clocks) / max(len(clocks), 1)]


def main():
    pid = subprocess.run(["pgrep", "-xo", OTHER], capture_output=True, text=True).stdout.strip()
    print(f"{supply()}, load {os.getloadavg()[0]:.1f}")
    if pid:
        c, g, _ = during(pid, 2)
        print(f"{OTHER} without Lyrivo: cpu {c:.1f} %, gpu {g:.1f} %")
    print(f"{'':10} {'glass':5} | {'cpu %':>6} {'gpu %':>6} {'fps':>5} {'gpu ms':>6} {'work ms':>7} {'worst gap':>9} | {OTHER} cpu %  gpu %   MHz  size")
    for name, args in CASES:
        for glass in GLASS:
            cmd = [APP, "--page", "settings", "--glass", glass, "--seconds", str(SECONDS), "--full", *args]
            p = subprocess.Popen(cmd, stdout=subprocess.PIPE, text=True)
            time.sleep(WARM + 0.3)
            c, g, mhz = during(pid or os.getpid(), SECONDS - 0.6)
            m = json.loads(p.communicate(timeout=30)[0])
            print(
                f"{name:10} {glass:5} | {m['cpu_percent']:6.1f} {m['gpu_percent']:6.1f} {m['frames'] / m['seconds']:5.1f} "
                f"{m['gpu_ms_each']:6.2f} {m['work_ms'][0]:7.2f} {m['between_ms'][2]:9.1f} | {c:10.1f} {g:6.1f} {mhz:5.0f}  {m['size'][0]}x{m['size'][1]}",
                flush=True,
            )


main()
