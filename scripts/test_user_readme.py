"""Checks that the user README names every item of the settings window.

Run: python3 -I -m unittest discover -s scripts

Why: the "One space" item was added to the settings window, but the settings
section of the README in the zip (packaging/windows/README.md) was not
updated (docs/incidents/0049-settings-item-missing-from-user-readme.md).
Every label of a row of the settings window (the second argument of `row` in
crates/app/src/settings.rs) must appear, ignoring case, in both the Japanese
("### 設定") and the English ("### Settings") settings sections of the README.
The switch of the hidden extras (HIDDEN) is the one exception: the README
must not name it anywhere. This only
checks that each item is named; whether the description is right
is left to the review.
"""

import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
SETTINGS = ROOT / "crates" / "app" / "src" / "settings.rs"
README = ROOT / "packaging" / "windows" / "README.md"
# `row(ui, "Label", ...)`, with or without line breaks between the arguments.
ROW = re.compile(r"\brow\(\s*ui\s*,\s*\"([^\"]+)\"")
# Every call of `row`, whatever its label; the definition (`fn row(`) is not a call.
CALL = re.compile(r"(?<!fn )\brow\(")
# The headings of the settings sections, in the order of the README.
SECTIONS = ("### 設定", "### Settings")
# The window has had at least these rows since v0.3.0; fewer means that ROW
# no longer matches the code.
MIN_ROWS = 10
# Labels the user README must not name anywhere, ignoring case: the switch
# of the hidden extras (`extras.surprises`). AGENTS.md ("ドキュメント") keeps the hidden extras and
# this switch out of the documents for users
# (docs/incidents/0054-readme-check-against-hidden-extras.md).
HIDDEN = {"Surprises"}


def labels(source):
    """The labels of the rows in the source of the settings window."""
    return ROW.findall(source)


def section(readme, heading):
    """The text under `heading` up to the next heading of the same or a higher level, or None."""
    lines = readme.splitlines()
    for i, line in enumerate(lines):
        if line == heading:
            end = next(
                (j for j in range(i + 1, len(lines)) if re.match(r"^#{1,3} ", lines[j])),
                len(lines),
            )
            return "\n".join(lines[i + 1 : end])
    return None


def errors(source, readme):
    """What is missing from the settings sections of `readme`, and the hidden items it names."""
    found = []
    rows = labels(source)
    if len(rows) < MIN_ROWS:
        found.append(f"only {len(rows)} rows found in the settings window; the pattern may be out of date")
    calls = len(CALL.findall(source))
    if calls != len(rows):
        found.append(
            f"{calls} calls of row, but {len(rows)} labels found; a label that is not a string literal is not checked"
        )
    for heading in SECTIONS:
        text = section(readme, heading)
        if text is None:
            found.append(f"no {heading!r} section in the README")
            continue
        for label in rows:
            if label in HIDDEN:
                continue
            if label.lower() not in text.lower():
                found.append(f"{heading!r} does not name the item {label!r}")
    for label in sorted(HIDDEN):
        if label.lower() in readme.lower():
            found.append(f"the README names the hidden item {label!r}")
    return found


class FunctionTest(unittest.TestCase):
    SOURCE = """
        row(ui, "Speed", None, |ui| {});
        row(
            ui,
            "One space",
            Some("..."),
            |ui| {},
        );
    """

    def test_labels_are_found_on_one_line_and_across_lines(self):
        self.assertEqual(labels(self.SOURCE), ["Speed", "One space"])

    def test_a_section_ends_at_the_next_heading(self):
        readme = "## 日本語\n\n### 設定\n\nA\n\n#### Detail\n\nB\n\n### 次\n\nC\n"
        self.assertEqual(section(readme, "### 設定").split(), ["A", "####", "Detail", "B"])
        self.assertIsNone(section(readme, "### Settings"))

    def test_a_missing_item_is_reported_for_each_language(self):
        source = self.SOURCE * MIN_ROWS
        readme = "### 設定\n\n速さ(Speed)\n\n### Settings\n\nthe speed, and one space\n"
        self.assertEqual(errors(source, readme), ["'### 設定' does not name the item 'One space'"] * MIN_ROWS)

    def test_a_row_whose_label_is_not_a_literal_is_reported(self):
        source = 'row(ui, "Speed", None, |ui| {});' * MIN_ROWS + "row(ui, LABEL, None, |ui| {});"
        source += "fn row(ui: &mut Ui, label: &str) {}"
        readme = "### 設定\n\nSpeed\n\n### Settings\n\nSpeed\n"
        self.assertEqual(
            errors(source, readme),
            [f"{MIN_ROWS + 1} calls of row, but {MIN_ROWS} labels found; a label that is not a string literal is not checked"],
        )

    def test_too_few_rows_are_reported(self):
        readme = "### 設定\n\nSpeed One space\n\n### Settings\n\nSpeed One space\n"
        self.assertEqual(len(errors(self.SOURCE, readme)), 1)
        self.assertIn("only 2 rows", errors(self.SOURCE, readme)[0])

    def test_the_switch_of_the_hidden_extras_is_not_required(self):
        source = 'row(ui, "Speed", None, |ui| {});' * MIN_ROWS + 'row(ui, "Surprises", None, |ui| {});'
        readme = "### 設定\n\nSpeed\n\n### Settings\n\nSpeed\n"
        self.assertEqual(errors(source, readme), [])

    def test_the_switch_of_the_hidden_extras_named_anywhere_is_reported(self):
        source = 'row(ui, "Speed", None, |ui| {});' * MIN_ROWS
        readme = "Rare surprises.\n\n### 設定\n\nSpeed\n\n### Settings\n\nSpeed\n"
        self.assertEqual(errors(source, readme), ["the README names the hidden item 'Surprises'"])

    def test_a_missing_section_is_reported(self):
        source = 'row(ui, "Speed", None, |ui| {});' * MIN_ROWS
        self.assertEqual(errors(source, "### 設定\n\nSpeed\n"), ["no '### Settings' section in the README"])


class RepositoryTest(unittest.TestCase):
    def test_the_readme_names_every_item_of_the_settings_window(self):
        source = SETTINGS.read_text(encoding="utf-8")
        readme = README.read_text(encoding="utf-8")
        self.assertEqual(errors(source, readme), [])


if __name__ == "__main__":
    unittest.main()
