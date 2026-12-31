#!/usr/bin/env python3
"""Made-up songs for the debug build of the Android app, to look at screens without an account.

    tools/android-demo.py [playing] [bench] [nolyrics] [many] [ms=59000] [song=2] [translate=fa] [--serial emulator-5580]

The songs, their covers and their words are invented; covers are drawn here and served from
files of the app itself.
"""
import datetime, json, subprocess, sys

SONGS = [
    ("Paper Boats", "Nora Vale", "Low Tide", 222),
    ("Kitchen Light", "Ode & Ember", "Small Hours", 187),
    ("کوچه‌ی باران", "مهتاب نیک", "شب‌های بلند", 254),
    ("Second Summer", "The Lanterns", "Second Summer", 205),
    ("Glass Elevator", "Mira Sol", "Floors", 241),
    ("Northbound", "Tall Pines", "Maps", 198),
    ("Letters Home", "Nora Vale", "Low Tide", 263),
    ("چراغ آخر", "آوای شهر", "ایستگاه", 231),
    ("Slow Bloom", "Hana Reed", "Garden", 176),
    ("The Night We Drove All the Way to the Sea and Never Once Turned the Radio Down", "The Northern Lighthouse Keepers' Evening Orchestra & Choir", "Songs for People Who Cannot Sleep: Deluxe Edition", 412),
]
LINES = [(14, "I folded up the morning news", 5), (19, "And set it on the stream", 5), (24, "A little boat of yesterdays", 6), (30, "To carry half a dream", 7), (46, "The river never asked my name", 6), (52, "It only took it slow", 5), (57, "Past every light I left turned on", 6), (63, "And every place I know", 8), (78, "So let the paper boats go", 7), (85, "Let them drift, let them fold", 7), (92, "What the water wants to keep", 6), (98, "Was never mine to hold", 9), (121, "I found one in the reeds today", 6), (127, "The ink had all run blue", 6), (133, "But I could read the final word", 6), (139, "It still belonged to you", 9)]
# The first song in Persian and in Spanish, as Google gives them.
TRANSLATED = {
    "fa": ["اخبار صبح را جمع کردم", "و آن را روی جریان قرار دهید", "قایق کوچک دیروز", "برای حمل نیمی از رویا", "رودخانه هرگز نام من را نپرسید", "فقط آهسته طول کشید", "از هر چراغی که گذاشتم روشن گذشت", "و هر جایی که می‌شناسم", "پس بگذارید قایق‌های کاغذی بروند", "بگذارید آنها رانده شوند، بگذارید تا شوند", "چیزی که آب می‌خواهد نگه دارد", "هرگز مال من نبود که نگه دارم", "امروز یکی را در نیزارها پیدا کردم", "جوهر همه آبی شده بود", "اما من توانستم کلمه پایانی را بخوانم", "هنوز مال تو بود"],
    "es": ["Doblé las noticias de la mañana", "Y ponlo en la transmisión", "Un barquito de ayer", "Para llevar medio sueño", "El río nunca preguntó mi nombre", "Sólo fue lento", "Más allá de cada luz que dejé encendida", "Y cada lugar que conozco", "Así que deja ir los barcos de papel.", "Déjalos ir, déjalos plegarse", "Lo que el agua quiere conservar", "Nunca fue mío para sostener", "Encontré uno en los juncos hoy", "Toda la tinta se había vuelto azul.", "Pero pude leer la última palabra.", "todavía te pertenecía"],
}
PERSIAN = [(10, "باران که می‌زند به کوچه", 6), (17, "نام تو را صدا می‌کنم", 6), (24, "چراغ خانه روشن است", 6), (31, "و من هنوز در راهم", 7), (46, "بگو که شب تمام می‌شود", 7), (54, "بگو که صبح نزدیک است و پنجره‌ها دوباره باز می‌شوند", 9), (64, "بگو که راه خانه را", 6), (71, "هنوز یادم هست", 8)]


def cover(k):
    return f"made-up:{k}"


def track(k, shared=False):
    t, a, al, s = SONGS[k % len(SONGS)]
    by = {"id": str(k % 2), "name": ["Sam", "Robin"][k % 2]} if shared else None
    return {"id": f"song{k}", "title": t, "artists": [{"name": a, "id": f"UC{a}"}], "album": {"name": al, "id": f"MPRE{al}"}, "duration_s": s, "cover": cover(k % len(SONGS)), "added": {"at": 1798000000 - k * 90000, "by": by}}


def card(kind, k):
    t, a, al, _ = SONGS[k % len(SONGS)]
    title = {"artist": a, "album": al, "playlist": al + " radio"}[kind]
    return {"kind": kind, "id": f"{kind}{k}", "title": title, "subtitle": a if kind != "artist" else "Artist", "cover": cover(k % len(SONGS))}


def tour(k, many):
    places = [("Tampa, FL", "The Orange Room", "4 miles"), ("Oslo, Norway", "Harbor Hall", None), ("New York", "Pier Nine", None), ("Montréal, QC, Canada", "Théâtre des Quais", None), ("Orlando, FL", "Lakeside Amphitheater at the Old Citrus Exchange", "78 miles"), ("Ciudad de México, CDMX, Mexico", "Foro del Agua", None)]
    sellers = [{"name": s, "url": "https://example.com"} for s in ("Ticketmaster", "Eventim", "See Tickets")]
    every = []
    for n in range(many):
        city, venue, near = places[(n + k) % len(places)]
        date = datetime.date(2027, 1, 14) + datetime.timedelta(days=9 * n + 5 * k)
        every.append({"date": date.isoformat(), "time": "8:00 PM", "city": city, "venue": venue, "near": near, "sellers": sellers if n % 4 == 1 else sellers[:1]})
    name = SONGS[k][1]
    return {"id": f"UC{name}", "name": name, "picture": cover(k), "about": f"{many} concerts, the next one in {every[0]['city']}", "all": every, "cut": many >= 21}


def demo(args):
    opts = dict(a.split("=") for a in args if "=" in a)
    song, ms = int(opts.get("song", 0)), int(opts.get("ms", 59000))
    lines = PERSIAN if song in (2, 7) else LINES
    lists = [("L0", "Ours", 2460), ("L1", "Favorites", 1861), ("L2", "For the road", 214), ("L3", "Quiet", 97), ("L4", "ایرانی", 388)]
    if "many" in args:
        lists += [(f"L{k}", f"List {k}", 10 * k) for k in range(5, 20)]
    account = {"name": "Sam Rivers", "premium": True, "handle": "@sam"}
    tracks = [track(k, True) for k in range(60)]
    return {
        "about": {"version": "0.1.1", "words": ["A player for YouTube Music, with the lyrics at its center. It is free, its source is open to everybody, and nothing about you is collected.", "Lyrivo is independent and has no connection to Google or YouTube."], "links": [["Source code", "https://github.com/BardiaT94/Lyrivo"], ["Report a problem", "https://github.com/BardiaT94/Lyrivo/issues"], ["Licenses", "https://github.com/BardiaT94/Lyrivo"]]},
        "who": {"state": "someone", "account": account, "accounts": {"now": "", "all": [{"id": "", "account": account}, {"id": "2", "account": {"name": "Robin", "premium": False}}]}, "adding": False},
        "library": {"lists": [{"id": i, "title": t, "subtitle": f"Sam • {n:,} tracks", "cover": cover(k + 2), "own": k < 4, "adds": k < 4, "pinned": k in (1, 2), "people": "Sam Rivers and Robin Hale" if k == 0 else "", "first_names": "Sam and Robin" if k == 0 else ""} for k, (i, t, n) in enumerate(lists)], "reading": False},
        "deck": {"song": track(song), "list": "L0", "going": "yes" if "playing" in args else "not", "ms": ms, "length_ms": SONGS[song][3] * 1000, "shuffled": False, "repeat": "off", "volume": 1.0, "lyrics_read": True, "translating": "de" if "translating" in args else None, "untranslated": "de" if "untranslated" in args else None},
        "lyrics": None if "nolyrics" in args else {"timed": True, "from": "youtube", "lines": [{"start_ms": a * 1000, "end_ms": (a + d) * 1000, "text": t, "verse": k % 4 == 0} for k, (a, t, d) in enumerate(lines)]},
        "translation": {"lang": opts["translate"], "from": "en", "lines": TRANSLATED[opts["translate"]]} if opts.get("translate") in TRANSLATED else None,
        "next": [track(k) for k in range(1, 9)],
        "ratings": {"song0": "like"},
        "downloads": {"L3": {"here": 15, "all": 15, "state": "enough"}, "L0": {"here": 412, "all": 2460, "state": "coming"}, "L1": {"here": 1861, "all": 1861, "state": "here"}, "L2": {"here": 0, "all": 214, "state": "large", "trouble": "Your downloads would take about 21.3 GB. That is more than 10 GB."}},
        "add_list": {"id": "L0", "title": "Ours", "songs": ["song1", "song4"]},
        "room": {"most_mb": 1000, "saver": False, "some": True, "used": "84 songs, 512 MB", "loaded": "33 songs, 290 MB", "warn": True, "choices": [{"mb": m, "name": n} for m, n in ((0, "Nothing"), (250, "250 MB"), (500, "500 MB"), (1000, "1 GB"), (2000, "2 GB"), (5000, "5 GB"), (10000, "10 GB"))]},
        "comments": {"song": f"song{song}", "count": "1,204", "off": False, "more": False, "reading": False, "all": [
            {"id": "a", "by": "@tidewatcher", "face": cover(3), "when": "2 years ago", "text": "The line about the reeds gets me every single time ❤️", "likes": "1.2K", "loved": True, "count": "3", "answered": True},
            {"id": "b", "by": "@noravale", "face": cover(0), "artist": True, "when": "2 years ago", "text": "Written in one evening, on a kitchen table. Thank you for listening 🌊", "likes": "4.8K"},
            {"id": "c", "by": "@baran", "face": cover(2), "when": "3 months ago", "text": "این آهنگ من را یاد خانه‌ی مادربزرگم می‌اندازد. هر شب گوش می‌دهم 🌙", "likes": "87"},
            {"id": "d", "by": "@longwayhome", "face": cover(6), "when": "1 year ago", "text": "I heard this for the first time on a night bus, somewhere between two towns I never learned the names of. The driver had the radio on low and nobody was talking.\n\n" * 3, "likes": "215"},
            {"id": "e", "by": "@kiko", "face": cover(4), "when": "5 days ago", "text": "🍒😍🍒"}],
            "answers": {"a": {"more": True, "reading": False, "all": [{"id": "f", "by": "@harbor", "face": cover(5), "when": "1 year ago", "text": "@tidewatcher and then the ink runs blue", "likes": "12"}, {"id": "g", "by": "@noravale", "face": cover(0), "artist": True, "when": "1 year ago", "text": "That one is true, by the way", "likes": "340"}]}}},
        "concerts": {"followed": {"tours": [tour(0, 4), tour(2, 1)], "quiet": "Tall Pines"}, "heard": {"tours": [tour(3, 21)], "quiet": "Hana Reed, Mira Sol and 5 more"}, "others": {"tours": [tour(4, 1)], "quiet": ""}, "follows": 3, "done": 0, "of": 0, "nothing": "", "home": {"title": "2 concerts near you", "next": "Nora Vale on May 6 in Miami Beach, FL"}, "reading": False},
        "moods": {"it": [{"title": t, "all": [{"name": n, "id": n, "color": [[255, 141, 64], [51, 125, 255], [204, 0, 0], [123, 62, 219], [164, 197, 255], [255, 194, 0], [0, 165, 19]][len(n) % 7]} for n in names.split(", ")]} for t, names in (("Playlists for you", "Focus, Chill, Commute, Sleep"), ("Playlists for a mood", "Energize, Feel good, Party, Romance, Sad, Workout"), ("Playlists by genre", "Classical, Folk & acoustic, Jazz, Metal, Pop, Rock"))], "reading": False},
        "mood": {"Focus": {"it": [{"title": "Flow state", "cards": [card("playlist", k) for k in range(6)]}, {"title": "Quiet songs", "cards": [card("playlist", k) for k in range(5, -1, -1)]}], "reading": False}},
        "credits": {f"song{song}": {"it": [{"what": "Performed by", "names": "Nora Vale"}, {"what": "Written by", "names": "Nora Vale, Sam Rivers, Mira Sol, Robin Hale"}, {"what": "Produced by", "names": "Hana Reed"}, {"what": "Source", "names": "Tall Pines Records"}], "reading": False}},
        "releases": {"yours": [card("album", k) for k in range(6)], "others": [card("album", k) for k in range(5, -1, -1)], "songs": [track(k) for k in range(8)], "reading": False},
        "update": {"version": "9.9.0", "url": "https://github.com/BardiaT94/Lyrivo/releases"} if "newer" in args else None,
        "near": {"place": "Tampa, FL", "miles": 100, "choices": [{"miles": 50, "name": "50 miles"}, {"miles": 100, "name": "100 miles"}, {"miles": 250, "name": "250 miles"}, {"miles": None, "name": "Any"}]},
        "tours": {"UCNora Vale": tour(0, 4)},
        "home": {"mixes": [{**card("playlist", k), "kind": "song", "id": f"mix {k}"} for k in (3, 2, 8)] + [card("playlist", k) for k in range(4)], "around": [{"title": t, "cards": [card("playlist", (k + n) % 9) for k in range(6)]} for n, t in enumerate(("New Year's Eve celebrations", "Mindful instrumentals", "Forgotten favorites"))], "loved": [{"song": track(k), "songs": [track(k), track(k + 2), track(k + 5), track(k + 3)]} for k in (3, 2, 8)], "recent": [track(k) for k in (0, 9, 2, 1, 4, 5, 7)], "albums": [card("album", k) for k in range(6)], "shelves": [{"title": "Mixed for you", "cards": [card("playlist", k) for k in range(6)]}, {"title": "Artists like these", "cards": [card("artist", k) for k in range(6)]}], "reading": False},
        "songs": {"L3": {"title": "Quiet", "cover": None, "total": 60, "from": 0, "tracks": tracks, "reading": False}, "L0": {"title": "Ours", "cover": None, "total": 60, "from": 0, "tracks": tracks, "reading": False}},
        "artists": {"UCNora Vale": {"it": {"name": "Nora Vale", "known_by": "503K listeners each month", "picture": cover(0), "songs": [track(0), track(6)], "all_songs": "L9", "mix": "RDEM", "shelves": [{"title": "Albums", "cards": [card("album", 0), card("album", 3)]}], "about": "Nora Vale writes songs about water. " * 20, "from_wikipedia": True, "channel": "UC", "followed": False}, "reading": False}},
        "albums": {"MPRELow Tide": {"it": {"title": "Low Tide", "about": "Album, 2026", "artists": [{"name": "Nora Vale", "id": "UCNora Vale"}], "cover": cover(0), "list": "OLAK", "songs": [track(0), track(6)]}, "reading": False}},
    }


if __name__ == "__main__":
    args = sys.argv[1:]
    serial = "emulator-5580"
    if "--serial" in args:
        k = args.index("--serial")
        serial = args[k + 1]
        del args[k : k + 2]
    app = "io.github.bardiat94.lyrivo." + ("bench" if "bench" in args else "debug")
    adb = ["adb", "-s", serial, "shell"]
    tell = adb + [f"am broadcast -n {app}/io.github.bardiat94.lyrivo.Demo"]
    # The first time only makes the app's own folder, which nobody else can make for it.
    subprocess.run(tell, check=True, stdout=subprocess.DEVNULL)
    # In one step: the first call may still be reading the last one.
    subprocess.run(adb + [f"cd /sdcard/Android/data/{app}/files && cat > demo.part && mv demo.part demo.json"], input=json.dumps(demo(args), ensure_ascii=False).encode(), check=True)
    subprocess.run(tell, check=True, stdout=subprocess.DEVNULL)
