#!/usr/bin/env python3
"""Builds the sticker packs DM itself offers.

The packs are themed selections of openly licensed emoji art, one art family per pack (see
FAMILIES for each family's source and licence). This script downloads the art it needs,
converts every picture to a 256 pixel WebP, and writes:

  web/public/sticker-art/<pack>/<emoji>.webp   the pictures, served by the website
  web/public/sticker-art/LICENSES.md           who drew them and under which licence
  migrations/0061_default_sticker_packs.sql    the packs and their stickers

Run it from the repository root (needs Python 3, cwebp, rsvg-convert and, for the animated
pack, ImageMagick's `magick`; emojibase-data in web/node_modules names the emoji):

  python3 scripts/build-sticker-packs.py

Downloads are kept in .dev/sticker-sources (ignored by git), so a second run is offline.
A migration never changes once a database has applied it: to change the packs after 0061 has
shipped, give MIGRATION a new number and write the difference there instead.
"""

import json
import subprocess
import sys
import tempfile
import urllib.parse
import urllib.request
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CACHE = ROOT / ".dev" / "sticker-sources"
ART = ROOT / "web" / "public" / "sticker-art"
MIGRATION = ROOT / "migrations" / "0061_default_sticker_packs.sql"
EMOJIBASE = ROOT / "web" / "node_modules" / "emojibase-data"
# The website serves web/public at its root; SILICON_DM_URL's default is this origin.
BASE_URL = "https://dm.teamofsilicons.com/sticker-art"
SIZE = 256

FAMILIES = {
    "fluent": {
        "name": "Fluent Emoji",
        "credit": "Fluent Emoji by Microsoft (MIT licence)",
        "source": "https://github.com/microsoft/fluentui-emoji",
        "licence": "MIT",
        "licence_url": "https://github.com/microsoft/fluentui-emoji/blob/main/LICENSE",
    },
    "blob": {
        "name": "Blobmoji",
        "credit": "Blobmoji by C1710, after Google's Noto Emoji (Apache 2.0 licence)",
        "source": "https://github.com/C1710/blobmoji",
        "licence": "Apache 2.0",
        "licence_url": "https://github.com/C1710/blobmoji/blob/main/LICENSE",
    },
    "twemoji": {
        "name": "Twemoji",
        "credit": "Twemoji by Twitter and contributors (CC BY 4.0)",
        "source": "https://github.com/jdecked/twemoji",
        "licence": "CC BY 4.0",
        "licence_url": "https://creativecommons.org/licenses/by/4.0/",
    },
    "openmoji": {
        "name": "OpenMoji",
        "credit": "OpenMoji by the OpenMoji project (CC BY-SA 4.0)",
        "source": "https://openmoji.org",
        "licence": "CC BY-SA 4.0",
        "licence_url": "https://creativecommons.org/licenses/by-sa/4.0/",
    },
    "noto-animated": {
        "name": "Noto Emoji Animation",
        "credit": "Noto Emoji Animation by Google (CC BY 4.0)",
        "source": "https://googlefonts.github.io/noto-emoji-animation/",
        "licence": "CC BY 4.0",
        "licence_url": "https://creativecommons.org/licenses/by/4.0/",
    },
}

SMILEYS = ["face-smiling", "face-affection", "face-tongue", "face-hand"]
MOODS = ["face-neutral-skeptical", "face-sleepy", "face-unwell"]
WORRIES = ["face-concerned", "face-negative"]
HANDS = ["hand-fingers-open", "hand-fingers-partial", "hand-single-finger", "hand-fingers-closed", "hands", "hand-prop"]

# (slug, name, description, family, Unicode subgroups, first, most, starter)
# `first` skips that many emoji of the subgroups, so two packs can share a long subgroup.
PACKS = [
    # The five every account starts with.
    ("smileys", "Smileys", "Every kind of smile, in soft 3D.", "fluent", SMILEYS, 0, 30, True),
    ("animals", "Animals", "Pets, farm animals and friends from the forest.", "fluent", ["animal-mammal"], 0, 30, True),
    ("hearts", "Hearts", "Hearts in every colour, and a few sparks.", "fluent", ["heart", "emotion"], 0, 30, True),
    ("hands", "Hands", "Waves, thumbs, claps and high fives.", "fluent", HANDS, 0, 30, True),
    ("blob-smileys", "Blob smileys", "The round, squishy blobs.", "blob", SMILEYS, 0, 30, True),
    # Moving pictures weigh about 250 kB each, so this one is in the store, not among the starters.
    ("animated-smileys", "Animated smileys", "Faces that move.", "noto-animated", SMILEYS, 0, 12, False),
    # Fluent Emoji, 3D.
    ("moods", "Moods", "Unimpressed, sleepy or under the weather.", "fluent", MOODS, 0, 30, False),
    ("worries", "Worries", "Worried, sad, shocked and cross.", "fluent", WORRIES, 0, 30, False),
    ("costumes", "Costumes", "Party hats, glasses, ghosts, robots and monkeys.", "fluent", ["face-hat", "face-glasses", "face-costume", "monkey-face"], 0, 30, False),
    ("cats", "Cats", "One cat, nine moods.", "fluent", ["cat-face"], 0, 30, False),
    ("wild-animals", "Wild animals", "From the savannah, the mountains and the ice.", "fluent", ["animal-mammal"], 30, 30, False),
    ("birds-and-bugs", "Birds and bugs", "Everything with wings, and a few that crawl.", "fluent", ["animal-bird", "animal-bug"], 0, 30, False),
    ("sea-and-reptiles", "Sea life and reptiles", "Whales, fish, turtles and dinosaurs.", "fluent", ["animal-marine", "animal-reptile", "animal-amphibian"], 0, 30, False),
    ("plants", "Plants and flowers", "Bouquets, trees and leaves.", "fluent", ["plant-flower", "plant-other"], 0, 30, False),
    ("fruit", "Fruit", "A full fruit bowl.", "fluent", ["food-fruit"], 0, 30, False),
    ("vegetables", "Vegetables", "Fresh from the market.", "fluent", ["food-vegetable"], 0, 30, False),
    ("meals", "Meals", "Breakfast, lunch, dinner and snacks.", "fluent", ["food-prepared"], 0, 30, False),
    ("asian-kitchen", "Asian kitchen", "Sushi, ramen, dumplings and more.", "fluent", ["food-asian"], 0, 30, False),
    ("sweets", "Sweets", "Cake, ice cream and everything sugary.", "fluent", ["food-sweet"], 0, 30, False),
    ("drinks", "Drinks", "Coffee, tea, juice and a toast.", "fluent", ["drink", "dishware"], 0, 30, False),
    ("places", "Places", "Mountains, beaches, houses and landmarks.", "fluent", ["place-map", "place-geographic", "place-building"], 0, 30, False),
    ("on-the-road", "On the road", "Cars, trains, bikes and buses.", "fluent", ["transport-ground"], 0, 30, False),
    ("sea-and-sky", "By sea and sky", "Boats, planes and rockets.", "fluent", ["transport-water", "transport-air"], 0, 30, False),
    ("weather", "Weather", "Sun, moon, clouds and storms.", "fluent", ["sky-weather"], 0, 30, False),
    ("party", "Party", "Balloons, presents, fireworks and medals.", "fluent", ["event", "award-medal"], 0, 30, False),
    ("sports", "Sports", "Every ball, and what to hit it with.", "fluent", ["sport"], 0, 30, False),
    ("games", "Games and crafts", "Dice, puzzles, paint and yarn.", "fluent", ["game", "arts-crafts"], 0, 30, False),
    ("music", "Music", "Instruments, notes and speakers.", "fluent", ["music", "musical-instrument", "sound"], 0, 30, False),
    ("clothes", "Clothes", "A wardrobe, hats and shoes included.", "fluent", ["clothing"], 0, 30, False),
    ("tech", "Tech", "Phones, computers and cameras.", "fluent", ["phone", "computer", "light-video"], 0, 30, False),
    ("desk", "Desk", "Books, mail, pens and paper clips.", "fluent", ["book-paper", "mail", "writing", "office"], 0, 30, False),
    ("money", "Money", "Coins, notes and cards.", "fluent", ["money"], 0, 30, False),
    ("tools", "Tools and science", "Hammers, keys, microscopes and plasters.", "fluent", ["lock", "tool", "science", "medical"], 0, 30, False),
    ("home", "Home", "Furniture and the things around the house.", "fluent", ["household", "other-object"], 0, 30, False),
    ("zodiac", "Zodiac", "The twelve signs.", "fluent", ["zodiac"], 0, 30, False),
    # Blobmoji.
    ("blob-moods", "Blob moods", "Blobs that are tired, unsure or unwell.", "blob", MOODS, 0, 30, False),
    ("blob-worries", "Blob worries", "Blobs with a lot on their mind.", "blob", WORRIES, 0, 30, False),
    ("blob-cats", "Blob cats and costumes", "Blob cats, monkeys, ghosts and party hats.", "blob", ["cat-face", "monkey-face", "face-costume", "face-hat", "face-glasses"], 0, 30, False),
    ("blob-hearts", "Blob hearts", "Hearts and sparks, blob style.", "blob", ["heart", "emotion"], 0, 30, False),
    ("blob-hands", "Blob hands", "Waves, thumbs and claps, blob style.", "blob", HANDS, 0, 30, False),
    ("blob-animals", "Blob animals", "Animals, drawn round.", "blob", ["animal-mammal"], 0, 30, False),
    ("blob-nature", "Blob nature", "Birds, bugs and sea life, drawn round.", "blob", ["animal-bird", "animal-bug", "animal-marine"], 0, 30, False),
    ("blob-food", "Blob food", "Fruit and sweets, drawn round.", "blob", ["food-fruit", "food-sweet"], 0, 30, False),
    ("blob-party", "Blob party", "Balloons, presents and fireworks.", "blob", ["event"], 0, 30, False),
    # Twemoji.
    ("flat-smileys", "Flat smileys", "Clean, flat faces.", "twemoji", SMILEYS, 0, 30, False),
    ("flat-moods", "Flat moods", "Flat faces for every other feeling.", "twemoji", MOODS + WORRIES, 0, 30, False),
    ("flat-cats", "Flat cats", "Flat cat faces.", "twemoji", ["cat-face", "monkey-face"], 0, 30, False),
    ("flat-hearts", "Flat hearts", "Flat hearts in every colour.", "twemoji", ["heart", "emotion"], 0, 30, False),
    ("flat-hands", "Flat hands", "Flat waves, thumbs and claps.", "twemoji", HANDS, 0, 30, False),
    ("flat-animals", "Flat animals", "Flat animals.", "twemoji", ["animal-mammal"], 0, 30, False),
    ("flat-food", "Flat food", "Flat meals and snacks.", "twemoji", ["food-prepared"], 0, 30, False),
    ("flat-travel", "Flat travel", "Flat cars, trains and planes.", "twemoji", ["transport-ground", "transport-air"], 0, 30, False),
    ("flat-sports", "Flat sports and games", "Flat balls, bats and dice.", "twemoji", ["sport", "game"], 0, 30, False),
    ("flat-weather", "Flat weather", "Flat suns, moons and clouds.", "twemoji", ["sky-weather"], 0, 30, False),
    # OpenMoji.
    ("outline-smileys", "Outline smileys", "Hand-drawn faces with bold outlines.", "openmoji", SMILEYS, 0, 30, False),
    ("outline-moods", "Outline moods", "Outlined faces for every other feeling.", "openmoji", MOODS + WORRIES, 0, 30, False),
    ("outline-hearts", "Outline hearts", "Outlined hearts and sparks.", "openmoji", ["heart", "emotion"], 0, 30, False),
    ("outline-hands", "Outline hands", "Outlined waves, thumbs and claps.", "openmoji", HANDS, 0, 30, False),
    ("outline-animals", "Outline animals", "Outlined animals.", "openmoji", ["animal-mammal"], 0, 30, False),
    ("outline-plants", "Outline plants", "Outlined flowers, trees and leaves.", "openmoji", ["plant-flower", "plant-other"], 0, 30, False),
    ("outline-food", "Outline food", "Outlined fruit, vegetables and sweets.", "openmoji", ["food-fruit", "food-vegetable", "food-sweet"], 0, 30, False),
    ("outline-travel", "Outline travel", "Outlined cars, boats and planes.", "openmoji", ["transport-ground", "transport-water", "transport-air"], 0, 30, False),
    ("outline-tech", "Outline tech", "Outlined phones, computers and cameras.", "openmoji", ["phone", "computer", "light-video"], 0, 30, False),
    ("outline-party", "Outline party", "Outlined balloons, presents and medals.", "openmoji", ["event", "award-medal"], 0, 30, False),
]


def emoji_by_subgroup():
    """Unicode's emoji by subgroup name, in Unicode's order, without gendered duplicates."""
    data = json.loads((EMOJIBASE / "en" / "data.json").read_text())
    names = json.loads((EMOJIBASE / "meta" / "groups.json").read_text())["subgroups"]
    by = {}
    for entry in sorted(data, key=lambda entry: entry.get("order", 0)):
        if "subgroup" not in entry:
            continue
        codes = entry["hexcode"].split("-")
        # "man mage" and "woman mage" beside "mage": the pack keeps the one that is neither.
        if "2640" in codes or "2642" in codes:
            continue
        by.setdefault(names[str(entry["subgroup"])], []).append(entry)
    return by


def normal(name):
    return "".join(character for character in name.lower().replace("’", "'") if character.isalnum())


def fluent_paths():
    """Fluent's 3D picture for each emoji name (its folders are named, not numbered)."""
    listing = CACHE / "fluent-tree.json"
    if not listing.exists():
        fetch("https://api.github.com/repos/microsoft/fluentui-emoji/git/trees/main?recursive=1", listing)
    paths = {}
    for entry in json.loads(listing.read_text())["tree"]:
        path = entry["path"]
        if path.endswith("_3d.png") or path.endswith("_3d_default.png"):
            paths[normal(path.split("/")[1])] = path
    return paths


def codes(entry, keep_fe0f):
    parts = [part.lower() for part in entry["hexcode"].split("-")]
    return parts if keep_fe0f else [part for part in parts if part != "fe0f"]


def sources(family, entry, fluent):
    """The addresses to try for one emoji's picture in a family, most likely first."""
    if family == "fluent":
        path = fluent.get(normal(entry["label"]))
        return [f"https://cdn.jsdelivr.net/gh/microsoft/fluentui-emoji@main/{urllib.parse.quote(path)}"] if path else []
    if family == "blob":
        return [f"https://cdn.jsdelivr.net/gh/C1710/blobmoji@main/svg/emoji_u{'_'.join(codes(entry, False))}.svg"]
    if family == "twemoji":
        # Twemoji drops the variation selector unless the emoji is a joined sequence.
        parts = codes(entry, "200d" in entry["hexcode"].lower())
        return [f"https://cdn.jsdelivr.net/gh/jdecked/twemoji@latest/assets/svg/{'-'.join(parts)}.svg"]
    if family == "openmoji":
        return [f"https://cdn.jsdelivr.net/npm/openmoji@15.1.0/color/svg/{'-'.join(codes(entry, keep)).upper()}.svg" for keep in (True, False)]
    if family == "noto-animated":
        return [f"https://fonts.gstatic.com/s/e/notoemoji/latest/{'_'.join(codes(entry, keep))}/512.webp" for keep in (False, True)]
    raise ValueError(family)


def fetch(url, target):
    target.parent.mkdir(parents=True, exist_ok=True)
    request = urllib.request.Request(url, headers={"User-Agent": "sticker-pack-builder"})
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            body = response.read()
    except Exception:  # noqa: BLE001 - a missing picture is skipped, whatever the reason
        return False
    target.write_bytes(body)
    return True


def download(family, entry, fluent):
    """The cached source picture of one emoji, or None when the family has none."""
    urls = sources(family, entry, fluent)
    if not urls:
        return None
    target = CACHE / family / ("-".join(codes(entry, True)) + Path(urllib.parse.urlparse(urls[0]).path).suffix)
    missing = target.with_suffix(".missing")
    if target.exists() and target.stat().st_size:
        return target
    if missing.exists():
        return None
    if any(fetch(url, target) for url in urls):
        return target
    missing.parent.mkdir(parents=True, exist_ok=True)
    missing.touch()
    return None


def convert(source, target):
    target.parent.mkdir(parents=True, exist_ok=True)
    run = lambda *command: subprocess.run(command, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)  # noqa: E731
    if source.suffix == ".svg":
        with tempfile.TemporaryDirectory() as folder:
            png = Path(folder) / "sticker.png"
            run("rsvg-convert", "-w", str(SIZE), "-h", str(SIZE), "--keep-aspect-ratio", str(source), "-o", str(png))
            run("cwebp", "-quiet", "-q", "84", "-alpha_q", "100", str(png), "-o", str(target))
    elif source.suffix == ".png":
        run("cwebp", "-quiet", "-q", "84", "-alpha_q", "100", "-resize", str(SIZE), str(SIZE), str(source), "-o", str(target))
    else:  # an animated WebP: smaller and lossy, every frame kept
        run("magick", str(source), "-coalesce", "-resize", "240x240", "-define", "webp:lossless=false", "-define", "webp:method=6", "-quality", "55", str(target))


def sql(value):
    return "NULL" if value is None else "'" + str(value).replace("'", "''") + "'"


def build():
    slugs = [pack[0] for pack in PACKS]
    assert len(set(slugs)) == len(slugs), "pack slugs are unique"
    assert sum(pack[7] for pack in PACKS) == 5, "five starter packs"
    by_subgroup = emoji_by_subgroup()
    CACHE.mkdir(parents=True, exist_ok=True)
    fluent = fluent_paths()

    wanted = []
    for slug, _name, _description, family, subgroups, first, most, _starter in PACKS:
        entries = [entry for subgroup in subgroups for entry in by_subgroup[subgroup]][first:]
        wanted.append((slug, family, entries, most))
    with ThreadPoolExecutor(max_workers=16) as pool:
        found = list(pool.map(lambda want: [(entry, download(want[1], entry, fluent)) for entry in want[2]], wanted))

    rows = []
    built = set()
    for position, (pack, pictures) in enumerate(zip(PACKS, found)):
        slug, name, description, family, _subgroups, _first, most, starter = pack
        stickers = [(entry, source) for entry, source in pictures if source][:most]
        assert len(stickers) >= 6, f"{slug}: only {len(stickers)} pictures were found"
        pack_id = uuid.uuid5(uuid.NAMESPACE_URL, f"{BASE_URL}/{slug}")
        rows.append(
            "INSERT INTO dm.sticker_packs (id, name, description, published, position, starter, credit) VALUES "
            f"({sql(pack_id)}, {sql(name)}, {sql(description)}, true, {position}, {'true' if starter else 'false'}, {sql(FAMILIES[family]['credit'])});"
        )
        values = []
        for place, (entry, source) in enumerate(stickers):
            file = f"{slug}/{'-'.join(codes(entry, False))}.webp"
            target = ART / file
            if not target.exists():
                convert(source, target)
            built.add(target)
            url = f"{BASE_URL}/{file}"
            values.append(f"({sql(uuid.uuid5(uuid.NAMESPACE_URL, url))}, {sql(pack_id)}, {place}, {sql(url)}, {sql(entry['emoji'])})")
        rows.append("INSERT INTO dm.stickers (id, pack_id, position, image_url, emoji) VALUES\n    " + ",\n    ".join(values) + ";")
        print(f"{slug}: {len(stickers)} stickers")

    for stale in set(ART.glob("*/*.webp")) - built:
        stale.unlink()
    licences = ["# Sticker art", "", "The pictures in this folder are the stickers of the packs DM itself offers. Each pack uses one family of", "openly licensed emoji art, resized and converted to WebP by `scripts/build-sticker-packs.py`; every file keeps", "its source's licence.", "", "| Packs | Art | Licence |", "| --- | --- | --- |"]
    for key, family in FAMILIES.items():
        packs = ", ".join(f"`{pack[0]}`" for pack in PACKS if pack[3] == key)
        licences.append(f"| {packs} | [{family['name']}]({family['source']}) | [{family['licence']}]({family['licence_url']}) |")
    (ART / "LICENSES.md").write_text("\n".join(licences) + "\n")
    header = [
        "-- The sticker packs DM itself offers (DM 0.19): themed selections of openly licensed emoji art,",
        "-- served by the website from /sticker-art (web/public/sticker-art/LICENSES.md names each",
        "-- family's source and licence). The first five are the starter packs every account begins with.",
        "-- Written by scripts/build-sticker-packs.py; never edit it once a database has applied it.",
        "",
    ]
    MIGRATION.write_text("\n".join(header + rows) + "\n")
    total = sum(1 for _ in ART.glob("*/*.webp"))
    size = sum(file.stat().st_size for file in ART.glob("*/*.webp"))
    print(f"{len(PACKS)} packs, {total} stickers, {size / 1_048_576:.1f} MiB")


if __name__ == "__main__":
    sys.exit(build())
