"""Every sheet that reloads the page must wait for the NEW document, not the old one.

A wait such as `lang === 'en'` is already true in the old document when the browser speaks English, so the next
step evaluates while the reload commits: "Execution context was destroyed". The sheets set `window.__beforeReload`
before the reload and wait for it to be gone.
"""

import pathlib
import unittest

SHEETS = pathlib.Path(__file__).resolve().parent.parent / "TESTS" / "sheets"


class SheetReloadMarker(unittest.TestCase):
    def test_every_reloading_sheet_waits_for_the_new_document(self):
        reloading = [p for p in sorted(SHEETS.glob("*.sheet.lua")) if "location.reload" in p.read_text(encoding="utf-8")]
        self.assertGreaterEqual(len(reloading), 7, "positive control: the sheets that reload were found")
        for path in reloading:
            text = path.read_text(encoding="utf-8")
            with self.subTest(sheet=path.name):
                self.assertIn("window.__beforeReload = true", text)
                self.assertIn("window.__beforeReload === undefined", text)


if __name__ == "__main__":
    unittest.main()
