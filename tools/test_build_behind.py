"""Tests of scripts/build-behind.ps1, called the way build-install.ps1 calls it ($ErrorActionPreference 'Stop' in the
caller): a clone that lacks commits of its origin is told so, though it never fetched them, and is left as it was; a
clone that has them all, one whose origin is gone and a folder that is no checkout say nothing and do not stop the caller.
Windows PowerShell 5.1 is the shell of the test, as in test_build_id.py.

    python -m unittest discover -s tools -p "test_*.py"
"""

import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "build-behind.ps1"
SHELL = shutil.which("powershell.exe")


def git(cwd, *args):
    """git with an identity of its own and nothing of the settings of the person."""
    own = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]
    env = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
    done = subprocess.run(["git", *own, *args], cwd=cwd, env=env, capture_output=True, text=True, timeout=60, check=True)
    return done.stdout.strip()


def behind(cwd):
    """Runs build-behind.ps1 in cwd under a caller that stops on every error; returns (exit code, output)."""
    command = (
        "$ErrorActionPreference = 'Stop'; "
        f"$b = (& '{SCRIPT}' | Out-String).Trim(); "
        "Write-Output \"said=[$b]\""
    )
    done = subprocess.run(
        [SHELL, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", command],
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=60,
        env={**os.environ, "GIT_CEILING_DIRECTORIES": str(Path(cwd).parent)},
    )
    return done.returncode, done.stdout.strip() + done.stderr.strip()


def writable(remove, path, _):
    """git makes its objects read-only, and Windows does not delete such a file."""
    os.chmod(path, stat.S_IWRITE)
    remove(path)


@unittest.skipUnless(SHELL, "needs Windows PowerShell (powershell.exe)")
class BuildBehind(unittest.TestCase):
    def setUp(self):
        self.folder = Path(tempfile.mkdtemp(prefix="hub-desktop-build-behind-"))
        self.addCleanup(shutil.rmtree, self.folder, onerror=writable)
        self.origin = self.folder / "origin"
        self.clone = self.folder / "clone"
        self.origin.mkdir()
        git(self.origin, "init", "--quiet", "--initial-branch=main")
        git(self.origin, "commit", "--quiet", "--allow-empty", "-m", "one")
        git(self.folder, "clone", "--quiet", str(self.origin), str(self.clone))

    def test_a_clone_that_lacks_commits_is_told_so_and_stays_as_it_is(self):
        head = git(self.clone, "rev-parse", "HEAD")
        for text in ("two", "three"):
            git(self.origin, "commit", "--quiet", "--allow-empty", "-m", text)
        code, out = behind(self.clone)
        self.assertEqual(code, 0, out)
        self.assertIn("behind origin/main by 2 commit(s)", out)
        self.assertEqual(git(self.clone, "rev-parse", "HEAD"), head)

    def test_a_clone_with_every_commit_says_nothing(self):
        git(self.clone, "commit", "--quiet", "--allow-empty", "-m", "own")
        self.assertEqual(behind(self.clone), (0, "said=[]"))

    def test_without_the_server_or_a_checkout_the_caller_goes_on(self):
        git(self.clone, "remote", "set-url", "origin", str(self.folder / "gone"))
        self.assertEqual(behind(self.clone), (0, "said=[]"))
        plain = self.folder / "plain"
        plain.mkdir()
        self.assertEqual(behind(plain), (0, "said=[]"))


class BuildInstall(unittest.TestCase):
    def test_build_install_asks_before_it_builds(self):
        text = (ROOT / "scripts" / "build-install.ps1").read_text(encoding="utf-8")
        self.assertIn("build-behind.ps1", text)
        self.assertLess(text.index("build-behind.ps1"), text.index("Invoke-Step 'ui: pnpm install'"))


if __name__ == "__main__":
    unittest.main()
