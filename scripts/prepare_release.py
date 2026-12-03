#!/usr/bin/env python3
"""Check a release tag and write its release notes from CHANGELOG.md.

Used by .github/workflows/release.yml before anything is built. The tag must
be vX.Y.Z or vX.Y.Z-alpha.N (plan 0001, section 7.3), must match the
workspace version in Cargo.toml, and CHANGELOG.md must have a non-empty
section "## vX.Y.Z... (date)" for it. The section body becomes the notes
(only the x64 build is shipped for now, so there is no section on an arm64
build; ADR-0022). A full release also needs a finalized user
README (packaging/windows/README.md without the draft marker; plan 0001,
task 13). Pre-releases may ship the draft.

With --tag-date (the date the tag was made, YYYY-MM-DD in JST), a section
heading with another date gives a ::warning:: line for GitHub Actions; the
check still passes, as failing would mean making the tag again
(docs/incidents/0051-changelog-date-differs-from-tag.md).

Usage:
    python3 -I scripts/prepare_release.py TAG [--root DIR] [--notes FILE] [--tag-date YYYY-MM-DD]

Exit status: 0 when the notes were written, 1 when a check failed, 2 for a
usage error. Messages are in Japanese because the maintainer reads them.
"""

import argparse
import pathlib
import re
import sys
import tomllib

USER_README = "packaging/windows/README.md"
DRAFT_MARKER = "<!-- draft -->"
TAG_PATTERN = re.compile(r"v((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)(?:-alpha\.(?:0|[1-9][0-9]*))?)")


def version_of_tag(tag):
    """The version of a vX.Y.Z or vX.Y.Z-alpha.N tag, or None."""
    match = TAG_PATTERN.fullmatch(tag)
    return match.group(1) if match else None


def is_prerelease(version):
    return "-" in version


def workspace_version(cargo_text):
    return tomllib.loads(cargo_text)["workspace"]["package"]["version"]


DATE_PATTERN = re.compile(r"\d{4}-\d{2}-\d{2}")


def heading_date(changelog_text, version):
    """Date in the CHANGELOG heading of the version, or None without one."""
    heading = re.compile(rf"## v{re.escape(version)} \((\d{{4}}-\d{{2}}-\d{{2}})\)\s*")
    for line in changelog_text.splitlines():
        m = heading.fullmatch(line)
        if m:
            return m.group(1)
    return None


def release_notes(changelog_text, version):
    """Body of the CHANGELOG section of the version, or None when it is
    missing or empty."""
    lines = changelog_text.splitlines(keepends=True)
    heading = re.compile(rf"## v{re.escape(version)} \(\d{{4}}-\d{{2}}-\d{{2}}\)\s*")
    for i, line in enumerate(lines):
        if heading.fullmatch(line):
            body = []
            for rest in lines[i + 1 :]:
                if rest.startswith("## "):
                    break
                body.append(rest)
            text = "".join(body).strip()
            return text + "\n" if text else None
    return None


def use_utf8_output():
    # Why: same as check_publish_age.py; a Windows pipe is cp1252 and strict.
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")


def main(argv=None):
    use_utf8_output()
    parser = argparse.ArgumentParser(description="リリースのタグを確かめ、リリースノートを作る")
    parser.add_argument("tag")
    parser.add_argument("--root", default=".", help="リポジトリのルート")
    parser.add_argument("--notes", default="release-notes.md", help="リリースノートの出力先")
    parser.add_argument("--tag-date", help="タグを付けた日(JSTのYYYY-MM-DD)。見出しの日付と比べる")
    args = parser.parse_args(argv)
    if args.tag_date is not None and not DATE_PATTERN.fullmatch(args.tag_date):
        print(f"--tag-dateの形が正しくない: {args.tag_date!r}(YYYY-MM-DD)", file=sys.stderr)
        return 2

    version = version_of_tag(args.tag)
    if version is None:
        print(f"タグの形が正しくない: {args.tag!r}(vX.Y.Z か vX.Y.Z-alpha.N)", file=sys.stderr)
        return 1
    root = pathlib.Path(args.root)
    cargo = workspace_version((root / "Cargo.toml").read_text(encoding="utf-8"))
    if cargo != version:
        print(f"Cargo.tomlのバージョン({cargo})がタグ({args.tag})と一致しない", file=sys.stderr)
        return 1
    if not is_prerelease(version):
        readme = root / USER_README
        if not readme.is_file():
            print(f"正式なリリースには{USER_README}が要る", file=sys.stderr)
            return 1
        if DRAFT_MARKER in readme.read_text(encoding="utf-8"):
            print(f"{USER_README}がまだ下書き({DRAFT_MARKER}が残っている)", file=sys.stderr)
            return 1
    changelog = (root / "CHANGELOG.md").read_text(encoding="utf-8")
    notes = release_notes(changelog, version)
    if notes is None:
        print(f"CHANGELOG.mdに「## v{version} (日付)」の節がないか、中身が空", file=sys.stderr)
        return 1
    dated = heading_date(changelog, version)
    if args.tag_date is not None:
        # The release log then shows that the dates were compared.
        print(f"CHANGELOG.mdの見出しの日付({dated})と、タグを付けた日({args.tag_date}、JST)を比べた")
    if args.tag_date is not None and dated != args.tag_date:
        print(
            f"::warning::CHANGELOG.mdの見出しの日付({dated})が、タグを付けた日({args.tag_date}、JST)と違う。"
            "リリースのあとで見出しを直す(docs/development/release.mdのプレリリースの手順4)"
        )
    pathlib.Path(args.notes).write_text(notes, encoding="utf-8")
    kind = "プレリリース" if is_prerelease(version) else "リリース"
    print(f"{args.tag}({kind})のリリースノートを{args.notes}に書いた")
    return 0


if __name__ == "__main__":
    sys.exit(main())
