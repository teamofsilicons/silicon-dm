"""The default sticker packs: the migration and the pictures the website serves agree."""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MIGRATION = (ROOT / "migrations" / "0061_default_sticker_packs.sql").read_text()
ART = ROOT / "web" / "public" / "sticker-art"


class DefaultStickerPacks(unittest.TestCase):
    def test_the_store_starts_with_enough_packs_and_five_starters(self):
        packs = re.findall(r"INSERT INTO dm\.sticker_packs .*, \d+, (true|false), '", MIGRATION)
        self.assertGreaterEqual(len(packs), 50)
        self.assertEqual(packs.count("true"), 5)
        self.assertEqual(packs[:5], ["true"] * 5, "the starters lead the store")

    def test_every_sticker_has_its_picture(self):
        urls = re.findall(r"'https://dm\.teamofsilicons\.com/sticker-art/([a-z0-9-]+/[0-9a-f-]+\.webp)'", MIGRATION)
        self.assertGreater(len(urls), 1000)
        self.assertEqual(len(urls), len(set(urls)), "a picture is in one pack once")
        missing = [url for url in urls if not (ART / url).is_file()]
        self.assertEqual(missing, [])
        self.assertTrue((ART / "LICENSES.md").is_file())


if __name__ == "__main__":
    unittest.main()
