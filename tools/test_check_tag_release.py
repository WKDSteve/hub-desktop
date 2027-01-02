"""tools/check-tag-release.py: what counts as a complete release of a tag."""

import hashlib
import importlib.util
import io
import pathlib
import unittest
import zipfile

SPEC = importlib.util.spec_from_file_location("check_tag_release", pathlib.Path(__file__).with_name("check-tag-release.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)

TAG = "v1.2.3"
NAMES = tool.archives("1.2.3") + tool.SCRIPTS + (tool.BARE, "SHA256SUMS")


def digest(name):
    return hashlib.sha256(name.encode()).hexdigest()


def release(names=NAMES):
    assets = [{"name": n, "digest": f"sha256:{digest(n)}"} for n in names]
    sums = tool.parse_sums("".join(f"{digest(n)}  {n}\n" for n in names))
    return assets, sums


def failed(assets, sums):
    return [what for passed, what in tool.check_listing(TAG, assets, sums) if not passed]


class Listing(unittest.TestCase):
    def test_a_complete_release_passes(self):
        self.assertEqual(failed(*release()), [])

    def test_a_missing_system_is_named(self):
        gone = "hub-desktop-1.2.3-aarch64-apple-darwin.tar.gz"
        self.assertIn(f"the release carries {gone}", failed(*release([n for n in NAMES if n != gone])))

    def test_a_digest_that_differs_from_the_sums_fails(self):
        assets, sums = release()
        sums[tool.BARE] = "0" * 64
        self.assertEqual(failed(assets, sums), [f"{tool.BARE} has the digest SHA256SUMS names"])

    def test_a_file_the_sums_leave_out_fails(self):
        assets, sums = release()
        del sums[tool.BARE]
        self.assertEqual(failed(assets, sums), [f"SHA256SUMS lists {tool.BARE}"])

    def test_an_archive_of_another_version_is_said(self):
        old = "hub-desktop-1.2.2-aarch64-apple-darwin.tar.gz"
        self.assertTrue(any(old in what for what in failed(*release(NAMES + (old,)))))


class Program(unittest.TestCase):
    def zipped(self, body):
        out = io.BytesIO()
        with zipfile.ZipFile(out, "w") as archive:
            archive.writestr(tool.IN_ZIP, body)
        return out.getvalue()

    def test_the_same_bytes_are_the_same_program_and_others_are_not(self):
        self.assertTrue(tool.same_program(self.zipped(b"a hub"), b"a hub"))
        self.assertFalse(tool.same_program(self.zipped(b"a hub"), b"another"))


if __name__ == "__main__":
    unittest.main()
