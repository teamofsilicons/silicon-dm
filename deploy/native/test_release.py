import hashlib
import importlib.util
import json
import os
from pathlib import Path
import tarfile
import tempfile
import time
import unittest
from unittest import mock

spec = importlib.util.spec_from_file_location("release", Path(__file__).with_name("release.py"))
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)

REVISION = "a" * 40


class SettingsTests(unittest.TestCase):
    def test_docker_settings_mean_the_same_to_systemd(self):
        values = release.settings('# a comment\n\nPATH=/usr/bin\nKEY=a"b\\c$d`e #f=g\nEMPTY=\n'
                                  "DM_DATABASE_URL=postgres://host/dm?sslmode=verify-full&sslrootcert=/rds-ca.pem\n")
        self.assertEqual(values, {
            "KEY": 'a"b\\c$d`e #f=g', "EMPTY": "",
            "DM_DATABASE_URL": "postgres://host/dm?sslmode=verify-full&sslrootcert=/etc/silicon-dm/rds-ca.pem"})
        self.assertEqual(release.systemd({"KEY": values["KEY"], "EMPTY": ""}),
                         'KEY="a\\"b\\\\c\\$d\\`e #f=g"\nEMPTY=""\n')

    def test_refuses_a_line_that_is_no_setting(self):
        for line in ["KEY", "a key=1", "=1"]:
            with self.assertRaises(ValueError):
                release.settings(line)


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.stage = Path(folder.name).resolve() / "stage"
        (self.stage / "files/web/.next").mkdir(parents=True)
        self.base = self.stage.parent / "silicon-dm"
        self.calls = []
        patches = {"BASE": self.base, "runs_here": lambda path: None, "prepare": lambda: None, "database": lambda: {},
                   "containers": lambda *options: self.containers, "stop": lambda: self.calls.append("stop"),
                   "run": lambda *args, **options: self.calls.append(" ".join(args[:2])),
                   "migrate": lambda path, env: self.calls.append("migrate"), "start": self.start,
                   "start_containers": lambda env: self.calls.append("start containers")}
        for name, value in patches.items():
            patch = mock.patch.object(release, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        self.containers, self.broken = [], set()

    def start(self, path):
        self.calls.append("start " + path.name[0])
        release.point("current", path)
        if path.name in self.broken:
            raise RuntimeError("Not healthy")

    def staged(self, revision=REVISION):
        with tarfile.open(self.stage / "release.tar", "w") as archive:
            archive.add(self.stage / "files", ".")
        (self.stage / "release.json").write_text(json.dumps({"revision": revision, "platform": "linux/arm64"}))
        (self.stage / "SHA256SUMS").write_text("".join(
            f"{hashlib.sha256((self.stage / name).read_bytes()).hexdigest()}  {name}\n"
            for name in ["release.tar", "release.json"]))
        return self.stage

    def test_the_first_install_replaces_the_containers_and_a_failed_one_brings_them_back(self):
        self.containers, self.broken = release.CONTAINERS, {REVISION}
        with self.assertRaises(RuntimeError):
            release.install(self.staged(), REVISION)
        self.assertEqual(self.calls, ["docker stop", "stop", "migrate", "start a", "stop", "start containers"])
        self.calls.clear()
        self.broken = set()
        release.point("current", self.base / "nothing")  # what start_containers takes away
        release.install(self.stage, REVISION)
        self.assertEqual(self.calls, ["docker stop", "stop", "migrate", "start a"])

    def test_an_upgrade_that_fails_returns_to_the_release_before_and_rollback_goes_back_and_forth(self):
        self.containers = release.CONTAINERS
        release.install(self.staged(), REVISION)
        self.containers, self.broken = [], {"b" * 40}
        with self.assertRaises(RuntimeError):
            release.install(self.staged("b" * 40), "b" * 40)
        self.assertEqual(release.pointed("current").name, REVISION)
        self.assertIsNone(release.pointed("previous"))
        self.broken = set()
        for letter in "bcde":
            release.install(self.staged(letter * 40), letter * 40)
            made = time.time() + ord(letter)  # these are made within one tick of the clock
            os.utime(self.base / "releases" / (letter * 40), (made, made))
        self.assertEqual({path.name[0] for path in (self.base / "releases").iterdir()}, set("cde"))
        release.rollback()
        self.assertEqual((release.pointed("current").name[0], release.pointed("previous").name[0]), ("d", "e"))

    def test_refuses_a_changed_or_different_release_before_anything_stops(self):
        self.containers = release.CONTAINERS
        with self.assertRaises(ValueError):
            release.install(self.staged("b" * 40), REVISION)
        self.staged()
        with open(self.stage / "release.tar", "ab") as file:
            file.write(b"more")
        with self.assertRaises(ValueError):
            release.install(self.stage, REVISION)
        self.assertEqual(self.calls, [])


if __name__ == "__main__":
    unittest.main()
