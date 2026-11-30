"""Tests of scripts/build-id.ps1, called the way build-install.ps1 calls it ($ErrorActionPreference 'Stop' in the
caller): outside a checkout it names no build and does not stop the caller, inside this checkout it names the commit.
Windows PowerShell 5.1 is the one that throws on git's stderr, so it is the shell of the test; on a system without
powershell.exe the test is skipped.

    python -m unittest discover -s tools -p "test_*.py"
"""

import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "build-id.ps1"
SHELL = shutil.which("powershell.exe")


def build_id(cwd):
    """Runs build-id.ps1 in cwd under a caller that stops on every error; returns (exit code, output)."""
    command = (
        "$ErrorActionPreference = 'Stop'; "
        f"$b = (& '{SCRIPT}' | Out-String).Trim(); "
        "Write-Output \"build=[$b]\""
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


@unittest.skipUnless(SHELL, "needs Windows PowerShell (powershell.exe)")
class BuildId(unittest.TestCase):
    def test_outside_a_checkout_there_is_no_build_and_the_caller_goes_on(self):
        with tempfile.TemporaryDirectory(prefix="hub-desktop-build-id-") as folder:
            code, out = build_id(folder)
        self.assertEqual(code, 0, out)
        self.assertEqual(out, "build=[]")

    def test_in_this_checkout_the_build_is_the_commit(self):
        code, out = build_id(ROOT)
        self.assertEqual(code, 0, out)
        self.assertRegex(out, re.compile(r"^build=\[[0-9a-f]{7}(dirty)?\]$"))


if __name__ == "__main__":
    unittest.main()
