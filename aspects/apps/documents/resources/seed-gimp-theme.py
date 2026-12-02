#!/usr/bin/env python3
"""Merge the managed One Dark block into GIMP 3's personal gimp.css.

GIMP rewrites theme.css on every start and on every theme change, but it
never writes the personal gimp.css that theme.css imports last. This helper
therefore maintains exactly one marked block in that personal file:

* no file (or no GIMP config directory yet): leave everything alone;
* file exists and contains the managed markers: replace the block atomically;
* file exists without the markers: refuse to touch user content.

The GIMP config directory is created by GIMP's own first-run wizard, so this
helper never creates it.
"""

from pathlib import Path
import os
import stat
import sys
import tempfile

BEGIN = b"/* BEGIN nix-dotfiles managed GIMP theme */"
END = b"/* END nix-dotfiles managed GIMP theme */"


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


def managed_block(css: bytes) -> bytes:
    body = css.strip()
    return BEGIN + b"\n" + body + b"\n" + END + b"\n"


def replace_block(data: bytes, block: bytes) -> tuple[bytes, bool]:
    if data.count(BEGIN) != 1 or data.count(END) != 1:
        raise SeedError("malformed managed GIMP theme markers")
    start = data.index(BEGIN)
    end = data.index(END) + len(END)
    if start > end:
        raise SeedError("managed GIMP theme markers are out of order")
    # Keep the application's line break after the closing marker.
    suffix = data[end:]
    if not suffix.startswith(b"\n"):
        suffix = b"\n" + suffix if suffix else b"\n"
    replaced = data[:start] + block.rstrip(b"\n") + suffix
    return replaced, replaced != data


def main() -> int:
    if len(sys.argv) != 3:
        print(f"usage: {sys.argv[0]} TEMPLATE TARGET", file=sys.stderr)
        return 2
    template = Path(sys.argv[1])
    target = Path(sys.argv[2])

    try:
        reject_symlink_components(target)
        if target.is_symlink():
            raise SeedError(f"refusing symlink path: {target}")
        css = template.read_bytes()
        block = managed_block(css)
        # GIMP has never run here: do not create its configuration tree.
        if not target.parent.is_dir():
            return 0
        if not target.exists():
            if os.environ.get("DRY_RUN"):
                print(f"seed-gimp-theme: would create {target}")
                return 0
            atomic_write(target, block, 0o644)
            print(f"seed-gimp-theme: created {target}")
            return 0
        mode = stat.S_IMODE(target.stat().st_mode)
        data = target.read_bytes()
        if BEGIN not in data and END not in data:
            print(
                f"seed-gimp-theme: {target} has no managed block; leaving the "
                "existing personal theme untouched",
                file=sys.stderr,
            )
            return 0
        seeded, changed = replace_block(data, block)
        if not changed:
            return 0
        if os.environ.get("DRY_RUN"):
            print(f"seed-gimp-theme: would update the managed block in {target}")
            return 0
        atomic_write(target, seeded, mode)
        print(f"seed-gimp-theme: updated the managed block in {target}")
        return 0
    except (OSError, SeedError) as error:
        print(f"seed-gimp-theme: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
