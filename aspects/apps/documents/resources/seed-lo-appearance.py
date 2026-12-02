#!/usr/bin/env python3
"""Seed dark application colors into an existing LibreOffice user profile.

LibreOffice keeps user settings in registrymodifications.xcu and rewrites the
whole file from its own configuration layer on exit. The only safe boundary
is therefore a missing property: this helper inserts
Common/Appearance/ApplicationAppearance=2 (the schema's Dark application
colors) only when the property does not exist yet, never creates a missing
profile, refuses symlinks, and skips the write while LibreOffice is running
because the application would overwrite the file on exit.

LibreOffice's newer theming layer (Common/Appearance/LibreOfficeTheme) stays
user-owned: its checkbox lives in the GUI and the explicit value in the
profile is preserved.
"""

from pathlib import Path
import os
import stat
import sys
import tempfile
import xml.etree.ElementTree as ElementTree

OOR = "{http://openoffice.org/2001/registry}"
APPEARANCE_PATH = "/org.openoffice.Office.Common/Appearance"
ITEM = (
    f'<item oor:path="{APPEARANCE_PATH}">'
    '<prop oor:name="ApplicationAppearance" oor:op="fuse"><value>2</value></prop>'
    "</item>\n"
)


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


def libreoffice_running() -> bool:
    """Best-effort check for a running LibreOffice process (soffice.bin)."""
    proc = Path("/proc")
    if not proc.is_dir():
        return False
    for entry in proc.iterdir():
        if not entry.name.isdigit():
            continue
        try:
            cmdline = (entry / "cmdline").read_bytes()
        except OSError:
            continue
        if b"soffice" in cmdline:
            return True
    return False


def has_appearance(data: bytes) -> bool:
    root = ElementTree.fromstring(data)
    # The registry file uses unnamespaced <item>/<prop> elements; only their
    # attributes live in the oor namespace.
    for item in root.iter("item"):
        if item.get(OOR + "path") != APPEARANCE_PATH:
            continue
        for prop in item.iter("prop"):
            if prop.get(OOR + "name") == "ApplicationAppearance":
                return True
    return False


def seed(data: bytes) -> tuple[bytes, bool]:
    if has_appearance(data):
        return data, False
    closing = b"</oor:items>"
    index = data.rfind(closing)
    if index < 0:
        raise SeedError("registrymodifications.xcu has no </oor:items> root")
    prefix = data[:index]
    if prefix and not prefix.endswith(b"\n"):
        prefix += b"\n"
    seeded = prefix + ITEM.encode("utf-8") + data[index:]
    # Fail closed if the textual insertion is not well-formed XML.
    has_appearance(seeded)
    return seeded, True


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} TARGET", file=sys.stderr)
        return 2
    target = Path(sys.argv[1])

    try:
        reject_symlink_components(target)
        if target.is_symlink():
            raise SeedError(f"refusing symlink path: {target}")
        # LibreOffice creates its profile on first run; never create it here.
        if not target.is_file():
            return 0
        if libreoffice_running():
            print(
                "seed-lo-appearance: LibreOffice is running; skipping so its "
                "exit-time profile rewrite cannot lose the seeded value",
                file=sys.stderr,
            )
            return 0
        mode = stat.S_IMODE(target.stat().st_mode)
        data = target.read_bytes()
        seeded, changed = seed(data)
        if not changed:
            return 0
        if os.environ.get("DRY_RUN"):
            print(f"seed-lo-appearance: would set ApplicationAppearance in {target}")
            return 0
        atomic_write(target, seeded, mode)
        print(f"seed-lo-appearance: set ApplicationAppearance=2 in {target}")
        return 0
    except (OSError, SeedError, ElementTree.ParseError) as error:
        print(f"seed-lo-appearance: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
