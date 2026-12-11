#!/usr/bin/env python3
"""Seed the One Dark accent into an existing go-musicfox config.toml.

The locked go-musicfox 5.1.0 exposes a single theme color: [theme]
primaryColor, which its own config template generates as the NetEase red
#ea403f. The config is application-owned and may be rewritten when the user
changes settings, so this helper only replaces that documented stock default
with the shared One Dark blue and leaves every other byte, comment and
explicit choice alone. Missing files and missing [theme] sections are left to
the application's own migration; no config is created here.
"""

from pathlib import Path
import os
import re
import stat
import sys
import tempfile

STOCK_ACCENT = "#ea403f"
STOCK_COMMENT = "# 经典网易云音乐红"
COLOR_RE = re.compile(r'^(?P<prefix>\s*primaryColor\s*=\s*)"(?P<value>#[0-9a-fA-F]{6})"(?P<suffix>.*)$')


class SeedError(RuntimeError):
    pass


def reject_symlink_components(path: Path) -> None:
    """Reject the lexical path before resolving it, including ancestors."""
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


def accent(data: bytes, value: str) -> tuple[bytes, bool]:
    text = data.decode("utf-8")
    lines = text.splitlines(keepends=True)
    in_theme = False
    for index, line in enumerate(lines):
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            in_theme = stripped.lower() == "[theme]"
            continue
        if not in_theme:
            continue
        match = COLOR_RE.match(line.rstrip("\r\n"))
        if match is None:
            continue
        if match.group("value").lower() != STOCK_ACCENT:
            return data, False
        ending = line[len(line.rstrip("\r\n")) :]
        suffix = match.group("suffix")
        if suffix.strip() == STOCK_COMMENT:
            suffix = " # One Dark blue"
        replacement = f'{match.group("prefix")}"{value}"{suffix}{ending}'
        lines[index] = replacement
        return "".join(lines).encode("utf-8"), True
    return data, False


def main() -> int:
    if len(sys.argv) != 3:
        print(f"usage: {sys.argv[0]} ACCENT TARGET", file=sys.stderr)
        return 2
    value = sys.argv[1]
    target = Path(sys.argv[2])

    try:
        reject_symlink_components(target)
        if target.is_symlink():
            raise SeedError(f"refusing symlink path: {target}")
        # The application owns first-run creation; never create its config.
        if not target.is_file():
            return 0
        mode = stat.S_IMODE(target.stat().st_mode)
        data = target.read_bytes()
        try:
            seeded, changed = accent(data, value)
        except UnicodeDecodeError as error:
            raise SeedError(f"cannot decode {target}: {error}") from error
        if not changed:
            return 0
        if os.environ.get("DRY_RUN"):
            print(f"seed-musicfox-theme: would set theme.primaryColor in {target}")
            return 0
        atomic_write(target, seeded, mode)
        print(f"seed-musicfox-theme: set theme.primaryColor={value} in {target}")
        return 0
    except (OSError, SeedError) as error:
        print(f"seed-musicfox-theme: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
