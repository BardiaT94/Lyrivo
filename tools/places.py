#!/usr/bin/env python3
"""Makes crates/core/assets/places.gz: cities and ZIP codes with where they are, for the distance to a concert.

    tools/places.py FOLDER      with these files of GeoNames in it: cities500.zip, countryInfo.txt and
                                alternateNamesV2.zip from /export/dump/, US.zip from /export/zip/

https://download.geonames.org, license CC BY 4.0. Inside, as text: countries ("CC|name;other names"), an empty line,
cities by how many people live there ("name;other names|region|CC|latitude|longitude"), an empty line, and ZIP codes
("code|latitude|longitude", each the difference to the one before). Degrees are in hundredths.
"""
import csv, gzip, io, re, sys, unicodedata, zipfile
from pathlib import Path

CANADA = {"01": "AB", "02": "BC", "03": "MB", "04": "NB", "05": "NL", "07": "NS", "08": "ON", "09": "PE", "10": "QC", "11": "SK", "12": "YT", "13": "NT", "14": "NU"}
AUSTRALIA = {"01": "ACT", "02": "NSW", "03": "NT", "04": "QLD", "05": "SA", "06": "TAS", "07": "VIC", "08": "WA"}
ALIASES = {"TR": ["Turkey", "Türkiye"], "CZ": ["Czech Republic"], "GB": ["UK", "England", "Scotland", "Wales", "Northern Ireland"], "US": ["USA"], "AE": ["UAE"], "NL": ["Netherlands"], "MK": ["Macedonia"], "KR": ["Korea"]}
# Outside the US only from this size on, and names in the country's own languages from the other.
SMALL, LARGE = 15_000, 50_000


def plain(s):
    s = unicodedata.normalize("NFKD", s).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+", " ", s).strip()


def table(z, name):
    return csv.reader(io.TextIOWrapper(z.open(name), "utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)


def latin(s):
    return all(ord(c) < 0x250 for c in s) and not re.search(r"[|;]", s)


def main(folder):
    out = io.StringIO()
    tongues = {}
    for r in csv.reader(open(folder / "countryInfo.txt", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE):
        if r and not r[0].startswith("#"):
            out.write(f"{r[0]}|{';'.join([r[4], *ALIASES.get(r[0], [])])}\n")
            tongues[r[0]] = {"en", *(t.split("-")[0] for t in r[15].split(","))}
    out.write("\n")
    with zipfile.ZipFile(folder / "cities500.zip") as z:
        # Not the parts of a city that are listed beside it, nor abandoned places.
        rows = [r for r in table(z, "cities500.txt") if r[7] not in ("PPLH", "PPLQ", "PPLW") and (r[8] == "US" or r[7] != "PPLX" and int(r[14]) >= SMALL)]
    rows.sort(key=lambda r: -int(r[14]))
    large = {r[0]: r for r in rows if int(r[14]) >= LARGE}
    others = {}
    with zipfile.ZipFile(folder / "alternateNamesV2.zip") as z:
        for r in table(z, "alternateNamesV2.txt"):
            # Neither names of old times nor those people only say.
            if r[1] in large and r[2] in tongues[large[r[1]][8]] and latin(r[3]) and "1" not in r[6:8]:
                others.setdefault(r[1], []).append(r[3])
    known = set()
    for r in rows:
        name, cc, region = r[1], r[8], r[10]
        region = region if cc == "US" else {"CA": CANADA, "AU": AUSTRALIA}.get(cc, {}).get(region, "")
        names = {plain(name): name}
        for o in others.get(r[0], []):
            names.setdefault(plain(o), o)
        known.update((n, region) for n in names if cc == "US")
        out.write(f"{';'.join(names.values())}|{region}|{cc}|{round(float(r[4]) * 100)}|{round(float(r[5]) * 100)}\n")
    codes, towns = {}, 0
    with zipfile.ZipFile(folder / "US.zip") as z:
        for r in table(z, "US.txt"):
            if r[9] and r[10]:
                at = (round(float(r[9]) * 100), round(float(r[10]) * 100))
                codes[int(r[1])] = at
                # Towns too small for the list of cities, as the one with Red Rocks.
                if (plain(r[2]), r[4]) not in known and r[4]:
                    known.add((plain(r[2]), r[4]))
                    out.write(f"{r[2]}|{r[4]}|US|{at[0]}|{at[1]}\n")
                    towns += 1
    out.write("\n")
    before = (0, 0, 0)
    for code in sorted(codes):
        now = (code, *codes[code])
        out.write("|".join(str(a - b) for a, b in zip(now, before)) + "\n")
        before = now
    text = out.getvalue().encode()
    to = Path(__file__).parent.parent / "crates/core/assets/places.gz"
    to.parent.mkdir(exist_ok=True)
    to.write_bytes(gzip.compress(text, 9, mtime=0))
    print(f"{len(rows)} cities, {towns} small towns, {len(codes)} ZIP codes, {len(text) // 1000} KB, packed {to.stat().st_size // 1000} KB")


main(Path(sys.argv[1]))
