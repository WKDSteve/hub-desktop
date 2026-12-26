"""Tests of tools/check-rolling-workflow.py: each guard, taken out of a good workflow, is reported."""

import importlib.util
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("check_rolling_workflow", HERE / "check-rolling-workflow.py")
check = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(check)

GOOD = """jobs:
  prepare:
    runs-on: ubuntu-latest
  build:
    strategy:
      matrix:
        include:
          - name: linux
            runs-on: ubuntu-22.04
            experimental: false
          - name: macos
            experimental: false
    steps:
      - run: |
          cp "target/release/$PROGRAM" LICENSE stage/
          cp ui/node_modules/appkit-ui/THIRD_PARTY_NOTICES.md stage/
          tar -tzf "dist/$ASSET" > stage.list
          grep -qx "./$PROGRAM" stage.list
      - uses: actions/upload-artifact@x
        with:
          name: rolling-${{ matrix.name }}-${{ needs.prepare.outputs.short }}
  publish:
    needs: [prepare, build]
    if: ${{ !cancelled() && needs.prepare.outputs.current == 'true' && needs.build.result != 'failure' }}
    permissions:
      actions: read
    steps:
      - uses: actions/download-artifact@x
        with:
          pattern: rolling-*-${{ needs.prepare.outputs.short }}
      - name: Which files go up
        id: files
        run: |
          test -f dist/hub-desktop-windows-x86_64.exe
          test -f dist/hub-desktop-x86_64-unknown-linux-gnu.tar.gz
          gh api "repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID/jobs?per_page=100" > jobs.json
          python3 tools/rolling-files.py --dist dist --notes .github/rolling-notes.md --notes-out rolling-notes.md \\
            < jobs.json >> "$GITHUB_OUTPUT"
      - run: |
          tar -xzf dist/*x86_64-unknown-linux-gnu.tar.gz -C notices
      - uses: WKDSteve/appkit/release-kit/publish@x
        with:
          expect: ${{ steps.files.outputs.expect }}
          notices: notices/THIRD_PARTY_NOTICES.md
          notes-file: rolling-notes.md
"""


class CheckRollingWorkflow(unittest.TestCase):
    def test_the_good_workflow_passes(self):
        self.assertEqual(check.problems(GOOD), [])

    def test_the_real_workflow_passes(self):
        text = (HERE.parent / ".github" / "workflows" / "rolling.yml").read_text(encoding="utf-8")
        self.assertEqual(check.problems(text), [])

    def assert_reported(self, text, words):
        found = check.problems(text)
        self.assertTrue(any(words in line for line in found), found)

    def test_always_instead_of_not_cancelled(self):
        self.assert_reported(GOOD.replace("!cancelled()", "always()"), "lacks !cancelled()")
        self.assert_reported(GOOD.replace("!cancelled()", "always()"), "always()")

    def test_publish_without_the_failure_guard(self):
        self.assert_reported(GOOD.replace(" && needs.build.result != 'failure'", ""), "result != 'failure'")

    def test_artifact_names_not_bound_to_the_commit(self):
        self.assert_reported(GOOD.replace("-${{ needs.prepare.outputs.short }}\n  publish", "\n  publish"),
                             "artifact name")
        self.assert_reported(GOOD.replace("pattern: rolling-*-${{ needs.prepare.outputs.short }}",
                                          "pattern: rolling-*"), "artifact pattern")

    def test_a_listing_piped_into_grep_q(self):
        piped = GOOD.replace('tar -tzf "dist/$ASSET" > stage.list',
                             'tar -tzf "dist/$ASSET" | grep -qx "./$PROGRAM"')
        self.assert_reported(piped, "piped into grep -q")

    def test_no_publish_job(self):
        self.assertEqual(check.problems("jobs:\n  build:\n    x: 1\n"), ["no publish job"])


class CheckNotices(unittest.TestCase):
    def test_an_archive_without_the_notices_copy_is_reported(self):
        for text, check_it in ((GOOD, check.problems), (RELEASE, check.release_problems)):
            bare = text.replace("          cp ui/node_modules/appkit-ui/THIRD_PARTY_NOTICES.md stage/\n", "")
            self.assertTrue(any("without" in p and "THIRD_PARTY_NOTICES" in p for p in check_it(bare)), text[:20])

    def test_publish_without_the_notices_input_is_reported(self):
        for text, check_it in ((GOOD, check.problems), (RELEASE, check.release_problems)):
            bare = text.replace("          notices: notices/THIRD_PARTY_NOTICES.md\n", "")
            self.assertIn("publish: no `notices: notices/THIRD_PARTY_NOTICES.md`", check_it(bare))

    def test_publish_without_the_notices_unpack_is_reported(self):
        for text, check_it in ((GOOD, check.problems), (RELEASE, check.release_problems)):
            bare = text.replace("          tar -xzf dist/*x86_64-unknown-linux-gnu.tar.gz -C notices\n", "          true\n")
            self.assertTrue(any("unpacks the Linux archive" in p for p in check_it(bare)))


RELEASE = """jobs:
  build:
    runs-on: [self-hosted, windows]
    steps:
      - name: Build the program
        env:
          HUB_DESKTOP_RELEASE: "1"
  build-unix:
    strategy:
      matrix:
        include:
          - name: linux
            triple: x86_64-unknown-linux-gnu
            experimental: false
          - name: macos
            triple: aarch64-apple-darwin
            experimental: false
    steps:
      - name: Build the program
        env:
          HUB_DESKTOP_RELEASE: "1"
      - run: |
          cp target/release/hub-desktop LICENSE stage/
          cp ui/node_modules/appkit-ui/THIRD_PARTY_NOTICES.md stage/
          tar -tzf "dist/$name" > stage.list
          grep -qx "./hub-desktop" stage.list
  publish:
    needs: [check, build, build-unix]
    if: ${{ !cancelled() && needs.check.result == 'success' && needs.build.result == 'success' && needs.build-unix.result != 'failure' }}
    steps:
      - run: |
          test -f "dist/hub-desktop-${VERSION}-x86_64-pc-windows-msvc.zip" || exit 1
          test -f "dist/hub-desktop-${VERSION}-x86_64-unknown-linux-gnu.tar.gz" || exit 1
          test -f "dist/hub-desktop-${VERSION}-aarch64-apple-darwin.tar.gz" || exit 1
          test -f "dist/hub-desktop-windows-x86_64.exe" || exit 1
      - run: |
          tar -xzf dist/*x86_64-unknown-linux-gnu.tar.gz -C notices
      - uses: WKDSteve/appkit/release-kit/publish@x
        with:
          expect: 4
          notices: notices/THIRD_PARTY_NOTICES.md
"""


class CheckReleaseWorkflow(unittest.TestCase):
    def test_the_good_release_passes(self):
        self.assertEqual(check.release_problems(RELEASE), [])

    def test_the_real_release_passes(self):
        text = (HERE.parent / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8")
        self.assertEqual(check.release_problems(text), [])

    def test_release_publish_without_a_guard(self):
        found = check.release_problems(RELEASE.replace("!cancelled() && ", ""))
        self.assertIn("publish: its if lacks !cancelled()", found)
        found = check.release_problems(RELEASE.replace(" && needs.build-unix.result != 'failure'", ""))
        self.assertIn("publish: its if lacks needs.build-unix.result != 'failure'", found)

    def test_release_without_unix_legs(self):
        text = RELEASE.replace("  build-unix:\n", "  other:\n")
        self.assertIn("no build-unix job", check.release_problems(text))

    def test_release_with_a_piped_listing(self):
        piped = RELEASE.replace('tar -tzf "dist/$name" > stage.list', 'tar -tzf "dist/$name" | grep -q x')
        self.assertTrue(any("piped into grep -q" in p for p in check.release_problems(piped)))

    def test_release_publish_not_waiting_for_the_unix_legs(self):
        found = check.release_problems(RELEASE.replace("needs: [check, build, build-unix]", "needs: [check, build]"))
        self.assertIn("publish: it does not wait for build-unix (needs)", found)

    def test_release_publish_without_a_green_windows_build(self):
        found = check.release_problems(RELEASE.replace("needs.build.result == 'success' && ", ""))
        self.assertIn("publish: its if lacks needs.build.result == 'success'", found)

    def test_release_publish_joined_with_or(self):
        found = check.release_problems(RELEASE.replace("!cancelled() && needs.check", "!cancelled() || needs.check"))
        self.assertIn("publish: its if joins with || (every guard must hold)", found)

    def test_release_without_the_linux_file_check(self):
        text = RELEASE.replace('          test -f "dist/hub-desktop-${VERSION}-x86_64-unknown-linux-gnu.tar.gz" || exit 1\n', "")
        self.assertIn("publish: no test -f requires the Linux file", check.release_problems(text))

    def test_release_with_an_experimental_linux_leg(self):
        text = RELEASE.replace("triple: x86_64-unknown-linux-gnu\n            experimental: false",
                               "triple: x86_64-unknown-linux-gnu\n            experimental: true")
        self.assertIn("build-unix: the linux leg is not experimental: false", check.release_problems(text))

    def test_release_with_an_experimental_macos_leg(self):
        text = RELEASE.replace("triple: aarch64-apple-darwin\n            experimental: false",
                               "triple: aarch64-apple-darwin\n            experimental: true")
        self.assertIn("build-unix: the macos leg is not experimental: false", check.release_problems(text))

    def test_release_without_the_macos_file_check(self):
        text = RELEASE.replace('          test -f "dist/hub-desktop-${VERSION}-aarch64-apple-darwin.tar.gz" || exit 1\n', "")
        self.assertIn("publish: no test -f requires the macOS file", check.release_problems(text))

    def test_release_that_counts_its_files(self):
        text = RELEASE.replace("expect: 4", "expect: ${{ steps.files.outputs.count }}")
        self.assertIn("publish: expect is not fixed at 4 (Windows, Linux, macOS and bare Windows program are all "
                      "required)", check.release_problems(text))
        # The three archives alone are one short: the hub of a tag release would find no program to update from.
        self.assertIn("publish: expect is not fixed at 4 (Windows, Linux, macOS and bare Windows program are all "
                      "required)", check.release_problems(RELEASE.replace("expect: 4", "expect: 3")))

    def test_release_without_the_bare_program(self):
        text = RELEASE.replace('          test -f "dist/hub-desktop-windows-x86_64.exe" || exit 1\n', "")
        self.assertIn("publish: no test -f requires the bare Windows program file", check.release_problems(text))

    def test_a_release_build_without_its_mark(self):
        once = RELEASE.replace('        env:\n          HUB_DESKTOP_RELEASE: "1"\n', "", 1)
        self.assertEqual(check.release_problems(once), ['build: the program is not built with HUB_DESKTOP_RELEASE: "1"'])
        other = RELEASE.replace('HUB_DESKTOP_RELEASE: "1"', 'HUB_DESKTOP_RELEASE: "true"')
        self.assertIn('build-unix: the program is not built with HUB_DESKTOP_RELEASE: "1"',
                      check.release_problems(other))

    def test_a_release_with_the_mark_of_a_rolling_build(self):
        text = RELEASE.replace('HUB_DESKTOP_RELEASE: "1"', 'HUB_DESKTOP_RELEASE: "1"\n          HUB_DESKTOP_BUILD: x', 1)
        self.assertIn("a release sets HUB_DESKTOP_BUILD (the mark of a rolling build)", check.release_problems(text))


class CheckRollingRequiredLegs(unittest.TestCase):
    def test_rolling_without_the_windows_file_check(self):
        text = GOOD.replace("          test -f dist/hub-desktop-windows-x86_64.exe\n", "")
        self.assertIn("publish: no test -f requires the Windows file", check.problems(text))

    def test_rolling_with_an_experimental_linux_leg(self):
        text = GOOD.replace("runs-on: ubuntu-22.04\n            experimental: false",
                            "runs-on: ubuntu-22.04\n            experimental: true")
        self.assertIn("build: the linux leg is not experimental: false", check.problems(text))

    def test_rolling_with_an_experimental_macos_leg(self):
        text = GOOD.replace("- name: macos\n            experimental: false", "- name: macos\n            experimental: true")
        self.assertIn("build: the macos leg is not experimental: false", check.problems(text))

    def test_rolling_publish_that_does_not_let_the_tool_decide(self):
        for old, new, words in (
            ("      actions: read\n", "", "may not read the jobs"),
            ("        id: files\n", "", "no step has the id files"),
            ("actions/runs/$GITHUB_RUN_ID/jobs", "actions/runs/1/jobs", "does not ask for the jobs"),
            ("< jobs.json >>", "< other.json >>", "does not decide which files go up"),
            ("expect: ${{ steps.files.outputs.expect }}", "expect: 3", "not the number"),
            ("notes-file: rolling-notes.md", "notes-file: .github/rolling-notes.md", "does not get the words"),
        ):
            with self.subTest(words=words):
                self.assertEqual(GOOD.count(old), 1, old)
                found = check.problems(GOOD.replace(old, new))
                self.assertTrue(any(words in line for line in found), found)

    def test_a_rolling_build_with_the_mark_of_a_tag_release(self):
        text = GOOD.replace("          notes-file:", '        env:\n          HUB_DESKTOP_RELEASE: "1"\n          notes-file:')
        self.assertIn("the rolling build sets HUB_DESKTOP_RELEASE (the mark of a tag release)", check.problems(text))


def git_bash() -> str | None:
    """The bash that runs the step: on Windows the one of Git, never the WSL launcher of the PATH."""
    if os.name != "nt":
        return shutil.which("bash")
    path = r"C:\Program Files\Git\bin\bash.exe"
    return path if os.path.isfile(path) else None


@unittest.skipUnless(git_bash(), "n/a  no bash here")
class RunWhichFilesGoUp(unittest.TestCase):
    """The step of the real rolling.yml, run on a folder, with `gh` answering the jobs of a run."""

    FILES = {
        "windows": "hub-desktop-windows-x86_64.exe",
        "linux": "hub-desktop-x86_64-unknown-linux-gnu.tar.gz",
        "macos": "hub-desktop-aarch64-apple-darwin.tar.gz",
    }
    NOT_ACQUIRED = {"conclusion": "cancelled", "runner_id": 0, "steps": []}

    def run_step(self, legs: list[str], **changed) -> tuple[int, str]:
        text = (HERE.parent / ".github" / "workflows" / "rolling.yml").read_text(encoding="utf-8")
        found = re.search(r"^      - name: Which files go up\n(?:        .*\n)*?        run: \|\n((?:          .*\n)+)",
                          text, re.M)
        assert found, "rolling.yml has no step 'Which files go up'"
        jobs = [{"name": f"build ({leg})", "conclusion": "success", "runner_id": 7, "steps": [{}],
                 **changed.get(leg, {})} for leg in self.FILES]
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            for part in ("dist", "tools", ".github"):
                (root / part).mkdir()
            shutil.copy(HERE / "rolling-files.py", root / "tools")
            shutil.copy(HERE.parent / ".github" / "rolling-notes.md", root / ".github")
            (root / "answer.json").write_text(json.dumps({"jobs": jobs}), encoding="utf-8")
            for leg in legs:
                (root / "dist" / self.FILES[leg]).write_bytes(b"x")
            python = pathlib.Path(sys.executable).as_posix()
            script = f'gh() {{ cat answer.json; }}\npython3() {{ "{python}" "$@"; }}\n' + textwrap.dedent(found.group(1))
            env = {**os.environ, "GITHUB_OUTPUT": "output", "GITHUB_REPOSITORY": "o/r", "GITHUB_RUN_ID": "1"}
            done = subprocess.run([git_bash(), "--noprofile", "--norc", "-e", "-o", "pipefail", "-c", script],
                                  cwd=folder, env=env, capture_output=True, timeout=60)
            out = root / "output"
            return done.returncode, out.read_text(encoding="utf-8") if out.exists() else ""

    def test_all_three_files_go_up(self):
        self.assertEqual(self.run_step(["windows", "linux", "macos"]), (0, "expect=3\nmacos=true\n"))

    def test_a_mac_github_did_not_have_is_left_out(self):
        self.assertEqual(self.run_step(["windows", "linux"], macos=self.NOT_ACQUIRED), (0, "expect=2\nmacos=false\n"))

    def test_a_red_mac_stops_the_step(self):
        code, out = self.run_step(["windows", "linux"], macos={"conclusion": "failure"})
        self.assertNotEqual(code, 0)
        self.assertEqual(out, "")

    def test_windows_and_linux_are_never_left_out(self):
        for leg in ("windows", "linux"):
            with self.subTest(leg=leg):
                code, out = self.run_step([other for other in self.FILES if other != leg], **{leg: self.NOT_ACQUIRED})
                self.assertNotEqual(code, 0)
                self.assertEqual(out, "")


class CheckMain(unittest.TestCase):
    def test_a_name_ending_in_release_yml_gets_the_rolling_rules(self):
        import io, contextlib, tempfile, pathlib as p
        with tempfile.TemporaryDirectory() as folder:
            path = p.Path(folder) / "prerelease.yml"
            path.write_text(GOOD, encoding="utf-8")
            argv = check.sys.argv
            check.sys.argv = ["x", str(path)]
            try:
                with contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(check.main(), 0)
            finally:
                check.sys.argv = argv

    def test_an_unreadable_path_does_not_hide_the_others(self):
        import io, contextlib, tempfile, pathlib as p
        with tempfile.TemporaryDirectory() as folder:
            bad = p.Path(folder) / "rolling.yml"
            bad.write_text(GOOD.replace("!cancelled() && ", ""), encoding="utf-8")
            argv = check.sys.argv
            check.sys.argv = ["x", str(p.Path(folder) / "missing.yml"), str(bad)]
            out = io.StringIO()
            try:
                with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(check.main(), 2)
            finally:
                check.sys.argv = argv
            self.assertIn("lacks !cancelled()", out.getvalue())


if __name__ == "__main__":
    unittest.main()
