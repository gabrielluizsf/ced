"""Rode com: python3 .github/scripts/test_next_version.py"""
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

import next_version as nv

SCRIPT = str(pathlib.Path(nv.__file__).resolve())


class Numbers(unittest.TestCase):
    def test_each_kind_of_commit(self):
        v = lambda now, *msgs: nv.bump(now, [nv.parse(m) for m in msgs])
        self.assertEqual(v((0, 1, 0), "fix: a"), (0, 1, 1))
        self.assertEqual(v((0, 1, 9), "perf: a"), (0, 1, 10))
        self.assertEqual(v((0, 1, 3), "fix: a", "feat(git): b"), (0, 2, 0))
        self.assertEqual(v((0, 4, 2), "feat!: a"), (0, 5, 0))
        self.assertEqual(v((1, 4, 2), "fix: a\n\nBREAKING CHANGE: b"), (2, 0, 0))
        self.assertIsNone(v((1, 4, 2), "docs: a", "chore: b"))

    def test_other_messages_are_ignored(self):
        self.assertIsNone(nv.parse("Merge branch 'x'"))


class WholeRun(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.d = pathlib.Path(self.tmp.name)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "t")
        self.git("config", "user.email", "t@t.t")
        (self.d / "Cargo.toml").write_text('[package]\nname = "ced"\nversion = "0.9.0"\n\n[dependencies]\nx = { version = "1" }\n')
        (self.d / "Cargo.lock").write_text('[[package]]\nname = "a"\nversion = "0.9.0"\n\n[[package]]\nname = "ced"\nversion = "0.9.0"\n')
        (self.d / "CHANGELOG.md").write_text("# Changelog\n\n## v0.9.0\n\n- first\n")
        self.git("add", ".")
        self.commit("feat: first")

    def tearDown(self):
        self.tmp.cleanup()

    def git(self, *a):
        subprocess.run(["git", *a], cwd=self.d, check=True)

    def commit(self, msg):
        self.git("commit", "-q", "--allow-empty", "-m", msg)

    def run_script(self, **env):
        base = {k: v for k, v in os.environ.items() if not k.startswith("GITHUB_")}
        return subprocess.run([sys.executable, SCRIPT], cwd=self.d, env={**base, **env}, capture_output=True, text=True)

    def test_next_version_updates_the_files(self):
        self.git("tag", "v0.8.0")
        self.git("tag", "v0.9.0")
        self.commit("feat(tree): drag `$(files)`")
        self.commit("fix: the terminal")
        self.commit("docs: nothing")
        r = self.run_script()
        self.assertEqual((r.returncode, r.stdout), (0, "v0.10.0\n"), r.stderr)
        self.assertIn('version = "0.10.0"\n\n[dep', (self.d / "Cargo.toml").read_text())
        lock = (self.d / "Cargo.lock").read_text()
        self.assertIn('name = "a"\nversion = "0.9.0"', lock)
        self.assertIn('name = "ced"\nversion = "0.10.0"', lock)
        notes = (self.d / "notes.md").read_text()
        self.assertEqual(notes, "### New\n\n- **tree:** drag `$(files)`\n\n### Fixed\n\n- the terminal\n")
        log = (self.d / "CHANGELOG.md").read_text()
        self.assertEqual(nv.section(log, "v0.10.0"), notes)
        self.assertEqual(nv.section(log, "v0.9.0"), "- first\n")

    def test_nothing_new_releases_nothing(self):
        self.git("tag", "v0.9.0")
        self.commit("docs: a")
        out = self.d / "out"
        r = self.run_script(GITHUB_OUTPUT=str(out))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("nothing to release", r.stdout)
        self.assertFalse(out.exists() or (self.d / "notes.md").exists())

    def test_the_first_version_uses_the_written_text(self):
        out = self.d / "out"
        r = self.run_script(GITHUB_OUTPUT=str(out))
        self.assertEqual((r.stdout, out.read_text(), (self.d / "notes.md").read_text()), ("v0.9.0\n", "tag=v0.9.0\n", "- first\n"))
        (self.d / "CHANGELOG.md").write_text("# Changelog\n")
        self.assertNotEqual(self.run_script().returncode, 0)


if __name__ == "__main__":
    unittest.main()
