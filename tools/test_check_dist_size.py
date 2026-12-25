import importlib.util
import os
import re
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("check_dist_size", os.path.join(HERE, "check-dist-size.py"))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class CheckDistSize(unittest.TestCase):
    def make(self, root, name, size):
        path = os.path.join(root, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(b"x" * size)

    def test_a_folder_within_the_budget_passes_and_one_over_it_fails(self):
        with tempfile.TemporaryDirectory(prefix="dist-size-") as root:
            self.make(root, "app.js", 6 * 1024)
            self.make(root, "assets/style.css", 2 * 1024)
            ok, message = mod.check(root, 10)
            self.assertTrue(ok, message)
            ok, message = mod.check(root, 7)
            self.assertFalse(ok)
            self.assertIn("over budget", message)
            self.assertIn("app.js", message)

    def test_source_maps_do_not_count(self):
        with tempfile.TemporaryDirectory(prefix="dist-size-") as root:
            self.make(root, "app.js", 1024)
            self.make(root, "app.js.map", 500 * 1024)
            self.assertTrue(mod.check(root, 2)[0])

    def test_a_single_file_is_measured_as_it_is(self):
        with tempfile.TemporaryDirectory(prefix="dist-size-") as root:
            self.make(root, "page.html", 3 * 1024)
            self.assertTrue(mod.check(os.path.join(root, "page.html"), 4)[0])
            self.assertFalse(mod.check(os.path.join(root, "page.html"), 2)[0])

    def test_nothing_to_measure_is_an_error_not_a_small_page(self):
        with tempfile.TemporaryDirectory(prefix="dist-size-") as root:
            ok, message = mod.check(root, 100)
            self.assertFalse(ok)
            self.assertIn("holds no file", message)
            self.assertFalse(mod.check(os.path.join(root, "missing"), 100)[0])

    def test_a_pattern_fits_exactly_one_file(self):
        with tempfile.TemporaryDirectory(prefix="dist-size-") as root:
            pattern = os.path.join(root, "index-*.js")
            ok, message = mod.check(pattern, 100)
            self.assertFalse(ok)
            self.assertIn("fits 0 files", message)
            self.make(root, "index-a1.js", 3 * 1024)
            self.make(root, "index-a1.css", 50 * 1024)
            self.assertTrue(mod.check(pattern, 4)[0])
            self.assertFalse(mod.check(pattern, 2)[0])
            self.make(root, "index-b2.js", 1024)
            self.assertIn("fits 2 files", mod.check(pattern, 100)[1])


class TheSameBudgetsLocally(unittest.TestCase):
    def test_the_profile_full_measures_what_the_ci_measures(self):
        root = os.path.dirname(HERE)
        with open(os.path.join(root, ".github", "workflows", "ci.yml"), encoding="utf-8") as f:
            hosted = re.findall(r"check-dist-size\.py (\S+) --budget (\d+)", f.read())
        with open(os.path.join(root, ".testing.lua"), encoding="utf-8") as f:
            lua = f.read()
        steps = re.findall(r'\["([\w-]+)"\] = \{\s*run = \{ "python", "tools/check-dist-size\.py", "ui/(\S+)", "--budget", "(\d+)" \}', lua)
        self.assertEqual(len(hosted), 3)
        self.assertEqual(sorted((path, budget) for _name, path, budget in steps), sorted(hosted))
        full = re.findall(r'"([\w-]+)"', re.search(r"full = \{(.*?)\}", lua, re.S).group(1))
        for name, path, _budget in steps:
            build = "web-build" if path.startswith("dist-web/") else "ui-build"
            self.assertIn(name, full)
            self.assertLess(full.index(build), full.index(name), f"{name} measures what {build} built")


if __name__ == "__main__":
    unittest.main()
