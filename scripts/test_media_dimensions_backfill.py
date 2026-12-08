"""Pure checks for the media dimensions backfill: reading ffprobe reports and filling content."""
import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("backfill", Path(__file__).with_name("media_dimensions_backfill.py"))
backfill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(backfill)


def report(format_name, duration=None, *streams):
    return {"format": {"format_name": format_name, "duration": duration}, "streams": list(streams)}


class ClassifyTests(unittest.TestCase):
    def test_a_still_image_has_a_size_and_no_duration(self):
        self.assertEqual(backfill.classify(report("png_pipe", "0.04", {"codec_type": "video", "width": 640, "height": 480})),
                         {"width": 640, "height": 480})
        self.assertEqual(backfill.classify(report("gif", "2.5", {"codec_type": "video", "width": 480, "height": 270})),
                         {"width": 480, "height": 270})

    def test_a_video_has_a_size_and_a_duration_and_honours_rotation(self):
        portrait = {"codec_type": "video", "width": 1920, "height": 1080, "side_data_list": [{"rotation": -90}]}
        self.assertEqual(backfill.classify(report("mov,mp4,m4a,3gp,3g2,mj2", "12.5004", portrait, {"codec_type": "audio"})),
                         {"width": 1080, "height": 1920, "duration_milliseconds": 12500})

    def test_audio_has_only_a_duration_even_with_cover_art(self):
        cover = {"codec_type": "video", "width": 600, "height": 600, "disposition": {"attached_pic": 1}}
        self.assertEqual(backfill.classify(report("mp3", "3.2", {"codec_type": "audio"}, cover)),
                         {"duration_milliseconds": 3200})

    def test_unreadable_or_out_of_range_media_yields_nothing(self):
        self.assertEqual(backfill.classify(None), {})
        self.assertEqual(backfill.classify(report("ogg", "N/A", {"codec_type": "audio"})), {})
        self.assertEqual(backfill.classify(report("ogg", str(49 * 3600), {"codec_type": "audio"})), {})


class FillTests(unittest.TestCase):
    def test_only_empty_fields_are_filled(self):
        results = {"https://a/x.mp4": {"width": 10, "height": 20, "duration_milliseconds": 5},
                   "https://a/v.ogg": {"duration_milliseconds": 7},
                   "https://g/1.gif": {"width": 3, "height": 4}}
        content = {"message": "hi",
                   "attachments": [{"permanent_url": "https://a/x.mp4", "width": 1, "height": 2},
                                   {"permanent_url": "https://a/unknown"}],
                   "voice": {"permanent_url": "https://a/v.ogg", "duration_milliseconds": None},
                   "gif": {"provider_id": "1", "url": "https://g/1.gif"}}
        filled = backfill.fill_content(content, results)
        self.assertEqual(filled["attachments"][0],
                         {"permanent_url": "https://a/x.mp4", "width": 1, "height": 2, "duration_milliseconds": 5})
        self.assertEqual(filled["attachments"][1], {"permanent_url": "https://a/unknown"})
        self.assertEqual(filled["voice"]["duration_milliseconds"], 7)
        self.assertNotIn("width", filled["voice"])
        self.assertEqual((filled["gif"]["width"], filled["gif"]["height"]), (3, 4))
        self.assertEqual(content["attachments"][0], {"permanent_url": "https://a/x.mp4", "width": 1, "height": 2},
                         "the original snapshot is left untouched")
        self.assertEqual(backfill.missing_urls(filled), {"https://a/unknown"})

    def test_private_and_credentialed_urls_are_never_probed(self):
        for url in ["http://example.com/a.png", "https://user:pw@example.com/a.png",
                    "https://127.0.0.1/a.png", "https://localhost/a.png", "https://169.254.169.254/latest"]:
            self.assertFalse(backfill.public_https(url), url)


if __name__ == "__main__":
    unittest.main()
