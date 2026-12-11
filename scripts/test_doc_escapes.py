"""Checks that no file in docs/ or AGENTS.md holds a literal escape.

Run: python3 -I -m unittest discover -s scripts

Why: an escape of a character (a backslash, the letter u and four hex
digits) written in a tool input became that character in the file, and an
escape left in a document was copied into a tool input again
(docs/incidents/0053). Documents name such characters by code point (U+0027)
instead (docs/development/agent-procedures.md, section 7).
"""

import pathlib
import re
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Why a separate backslash: a literal escape in this file would be the
# same hazard.
BACKSLASH = "\\"
ESCAPE = re.compile(re.escape(BACKSLASH) + "u[0-9A-Fa-f]{4}")


def find(text):
    """Returns (line, column) of each escape, both counted from 1."""
    return [
        (number, match.start() + 1)
        for number, line in enumerate(text.splitlines(), 1)
        for match in ESCAPE.finditer(line)
    ]


def documents():
    out = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "AGENTS.md", "docs"],
        cwd=ROOT, capture_output=True, check=True,
    ).stdout.decode("utf-8")
    return [p for p in out.split("\0") if p]


def scan(paths):
    """Returns (path, line, column) of each escape in the text files."""
    found = []
    for path in paths:
        try:
            text = (ROOT / path).read_text(encoding="utf-8")
        except (FileNotFoundError, IsADirectoryError, UnicodeDecodeError):
            # A deleted file not yet staged, or an image: not a document.
            continue
        found += [(path, line, column) for line, column in find(text)]
    return found


class FindTest(unittest.TestCase):
    def test_finds_an_escape(self):
        text = "first\nthe form " + BACKSLASH + "u0027 here\n"
        self.assertEqual(find(text), [(2, 10)])

    def test_upper_case_hex_digits_are_found(self):
        self.assertEqual(find(BACKSLASH + "uFF01"), [(1, 1)])

    def test_a_code_point_or_a_short_form_is_not_an_escape(self):
        self.assertEqual(find("U+0027 and `" + BACKSLASH + "u` followed by four hex digits"), [])


class RepositoryTest(unittest.TestCase):
    def test_documents_have_no_escape(self):
        paths = documents()
        self.assertIn("AGENTS.md", paths)
        self.assertEqual(scan(paths), [], "write the code point (U+0027) instead of the escape")

    def test_a_missing_file_or_an_image_is_skipped(self):
        self.assertEqual(scan(["docs/no-such-file.md", "docs/design/mockups/microwave-scene.png"]), [])


if __name__ == "__main__":
    unittest.main()
