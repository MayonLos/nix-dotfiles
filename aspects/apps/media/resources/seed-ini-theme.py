#!/usr/bin/env python3
"""Seed one theme key into an application-owned INI file.

OBS Studio (user.ini) and Audacity (audacity.cfg) both own and rewrite their
configuration files. This helper only inserts a section/key that is absent,
preserving every other byte, so an explicit GUI choice always wins. Existing
files are never rewritten wholesale; only a missing file is created (with
--create), because the application's own defaults stay in charge otherwise.
"""

import argparse
import os
from pathlib import Path
import re
import stat
import sys
import tempfile

SECTION_RE = re.compile(r"^\s*\[(?P<name>[^\]]*)\]\s*$")
KEY_RE = re.compile(r"^\s*(?P<key>[^=\s][^=]*?)\s*=")


class SeedError(RuntimeError):
    pass


def reject_symlink_components(path: Path) -> None:
    """Reject the lexical path before resolving it, including sick ancestors."""
    absolute = Path(os.path.abspath(path))
    current = Path(absolute.anchor)
    for part in absolute.parts[1:]:
        current /= part
        if current.is_symlink():
            raise SeedError(f"refusing symlink path: {current}")


def atomic_write(path: Path, data: bytes, mode: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    reject_symlink_components(path)
    fd, temp_name = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    temp = Path(temp_name)
    try:
        with os.fdopen(fd, "wb") as output:
            output.write(data)
            output.flush()
            os.fsync(output.fileno())
        os.chmod(temp, mode)
        os.replace(temp, path)
    except BaseException:
        temp.unlink(missing_ok=True)
        raise


def split_sections(lines: list[str]) -> list[tuple[int, str]]:
    """Return (line index, section name) for every section header."""
    sections: list[tuple[int, str]] = []
    for index, line in enumerate(lines):
        match = SECTION_RE.match(line)
        if match is not None:
            sections.append((index, match.group("name")))
    return sections


def key_present(lines: list[str], start: int, stop: int, key: str) -> bool:
    for line in lines[start + 1 : stop]:
        match = KEY_RE.match(line)
        if match is not None and match.group("key").strip().lower() == key.lower():
            return True
    return False


def seed(data: bytes, section: str, key: str, value: str) -> tuple[bytes, bool]:
    text = data.decode("utf-8")
    lines = text.splitlines(keepends=True)
    sections = split_sections(lines)
    entry = f"{key}={value}\n"

    for index, name in sections:
        if name.lower() != section.lower():
            continue
        following = next((i for i, _ in sections if i > index), len(lines))
        if key_present(lines, index, following, key):
            return data, False
        lines.insert(index + 1, entry)
        return "".join(lines).encode("utf-8"), True

    # No such section yet: append it without touching the existing content.
    if lines and not lines[-1].endswith(("\n", "\r")):
        lines[-1] += "\n"
    if lines and lines[-1].strip():
        lines.append("\n")
    lines.append(f"[{section}]\n")
    lines.append(entry)
    return "".join(lines).encode("utf-8"), True


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--create", action="store_true", help="create a missing file")
    parser.add_argument("--section", required=True)
    parser.add_argument("--key", required=True)
    parser.add_argument("--value", required=True)
    parser.add_argument("path", type=Path)
    args = parser.parse_args()

    try:
        reject_symlink_components(args.path)
        if args.path.is_symlink():
            raise SeedError(f"refusing symlink path: {args.path}")
        if args.path.exists():
            mode = stat.S_IMODE(args.path.stat().st_mode)
            data = args.path.read_bytes()
            try:
                seeded, changed = seed(data, args.section, args.key, args.value)
            except UnicodeDecodeError as error:
                raise SeedError(f"cannot decode {args.path}: {error}") from error
            if not changed:
                return 0
            if os.environ.get("DRY_RUN"):
                print(f"seed-ini-theme: would set {args.section}.{args.key} in {args.path}")
                return 0
            atomic_write(args.path, seeded, mode)
            print(f"seed-ini-theme: set {args.section}.{args.key}={args.value} in {args.path}")
            return 0
        if not args.create:
            return 0
        if os.environ.get("DRY_RUN"):
            print(f"seed-ini-theme: would create {args.path}")
            return 0
        atomic_write(args.path, f"[{args.section}]\n{args.key}={args.value}\n".encode(), 0o644)
        print(f"seed-ini-theme: created {args.path}")
        return 0
    except (OSError, SeedError) as error:
        print(f"seed-ini-theme: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
