#!/usr/bin/env python3
"""Install the managed One Dark editor colour scheme into existing JetBrains
product config directories and seed the global scheme selection.

Safety rules:
  * Only product directories that already exist and are initialised (they have
    an `options` directory) are touched. Missing product directories are never
    created, and `.idea` project files are never written.
  * `colors/OneDarkMayon.icls` is only created when absent. A same-named file
    that already exists with different content is left untouched and reported
    (users may have edited or imported their own copy).
  * `options/colors.scheme.xml` is only written when it does not already select
    a colour scheme. An existing `<global_color_scheme name="...">` (or any
    other parseable content) wins; a file without that element only gets the
    missing component inserted. Unparseable files are left byte-identical.
  * Symlinked files/directories are refused; writes are atomic; re-running with
    unchanged inputs makes no changes.
"""

import argparse
import os
from pathlib import Path
import re
import stat
import sys
import tempfile
import xml.etree.ElementTree as ET

SCHEME_NAME = "OneDarkMayon"
APP_TAG = "application"
COMPONENT = "EditorColorsManagerImpl"
SCHEME_XML = (
    '<application>\n'
    '  <component name="EditorColorsManagerImpl">\n'
    '    <global_color_scheme name="OneDarkMayon" />\n'
    '  </component>\n'
    '</application>\n'
)


class SeedError(RuntimeError):
    pass


def reject_symlink_components(path: Path) -> None:
    """Reject a symlink anywhere along the lexical path, including ancestors."""
    absolute = Path(os.path.abspath(path))
    current = Path(absolute.anchor)
    for part in absolute.parts[1:]:
        current /= part
        if current.is_symlink():
            raise SeedError(f"refusing symlink path: {current}")


def atomic_write(path: Path, data: bytes, mode: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        reject_symlink_components(path)
        fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
        try:
            with os.fdopen(fd, "wb") as stream:
                stream.write(data)
                stream.flush()
                os.fsync(stream.fileno())
            os.chmod(temporary, mode)
            os.replace(temporary, path)
        except BaseException:
            Path(temporary).unlink(missing_ok=True)
            raise
    except OSError as error:
        raise SeedError(f"cannot write {path}: {error}") from error


def read_regular(path: Path) -> bytes | None:
    """Return file bytes, None when absent; refuse symlinks and non-files."""
    if path.is_symlink():
        raise SeedError(f"refusing symlink: {path}")
    if not path.exists():
        return None
    if not path.is_file():
        raise SeedError(f"not a regular file: {path}")
    return path.read_bytes()


def copy_scheme(product: Path, scheme: Path, dry_run: bool) -> str | None:
    colors = product / "colors"
    target = colors / f"{SCHEME_NAME}.icls"
    if colors.is_symlink() or target.is_symlink():
        raise SeedError(f"refusing symlink: {target}")
    data = scheme.read_bytes()
    existing = read_regular(target)
    if existing is not None:
        if existing == data:
            return None
        return f"kept existing {target} (content differs from the managed scheme)"
    if dry_run:
        return f"would install {target}"
    mode = 0o644
    atomic_write(target, data, mode)
    return f"installed {target}"


def find_component(root: ET.Element) -> ET.Element | None:
    for component in root.findall("component"):
        if component.get("name") == COMPONENT:
            return component
    return None


def seed_selection(product: Path, dry_run: bool) -> str | None:
    options = product / "options"
    target = options / "colors.scheme.xml"
    if options.is_symlink() or target.is_symlink():
        raise SeedError(f"refusing symlink: {target}")
    existing = read_regular(target)
    if existing is None:
        if dry_run:
            return f"would create {target}"
        atomic_write(target, SCHEME_XML.encode("utf-8"), 0o644)
        return f"created {target}"

    try:
        tree = ET.ElementTree(ET.fromstring(existing))
    except ET.ParseError:
        return f"kept unparseable {target}"
    root = tree.getroot()
    if root.tag != APP_TAG:
        return f"kept {target} (root element is <{root.tag}>, not <{APP_TAG}>)"
    component = find_component(root)
    selection = component.find("global_color_scheme") if component is not None else None
    if selection is not None:
        if selection.get("name"):
            # Explicit user selection always wins.
            return None
        mode = "selection"
    elif component is not None:
        mode = "component"
    else:
        mode = "application"
    text = existing.decode("utf-8")
    if dry_run:
        return f"would seed {target} ({mode})"
    updated = insert_selection(text, mode)
    # Round-trip through the parser before replacing anything: a malformed
    # result must never reach the IDE's config directory.
    ET.fromstring(updated.encode("utf-8"))
    if dry_run:
        return f"would seed {target}"
    atomic_write(target, updated.encode("utf-8"), stat.S_IMODE(target.stat().st_mode))
    return f"seeded {target}"


def insert_selection(text: str, mode: str) -> str:
    """Textual edit so unrelated components keep their exact formatting."""
    newline = "\r\n" if "\r\n" in text else "\n"
    selection = f'<global_color_scheme name="{SCHEME_NAME}" />'
    if mode == "selection":
        updated, count = re.subn(r"<global_color_scheme\b[^>]*/>", selection, text, count=1)
        assert count == 1
        return updated
    component = (
        f'{newline}  <component name="{COMPONENT}">'
        f"{newline}    {selection}"
        f"{newline}  </component>"
    )
    if mode == "component":
        # The component exists without a scheme child: add only that child.
        updated, count = re.subn(
            rf'(<component name="{COMPONENT}"[^>]*>)',
            lambda match: match.group(1) + newline + "    " + selection,
            text,
            count=1,
        )
        assert count == 1
        return updated
    close = text.rfind("</application>")
    if close < 0:
        # Self-closing <application />: the file holds no other state to keep.
        return SCHEME_XML
    return text[:close] + component + newline + text[close:]


def products(config_home: Path) -> list[Path]:
    root = config_home / "JetBrains"
    if root.is_symlink() or not root.is_dir():
        return []
    result = []
    for entry in sorted(root.iterdir()):
        if entry.is_symlink() or not entry.is_dir():
            continue
        # An options directory marks a product whose IDE has run at least once.
        if not (entry / "options").is_dir():
            continue
        result.append(entry)
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scheme", type=Path, help="managed OneDarkMayon.icls")
    parser.add_argument("config_home", type=Path)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    dry_run = args.dry_run or bool(os.environ.get("DRY_RUN"))
    try:
        if not args.scheme.is_file():
            raise SeedError(f"managed scheme is missing: {args.scheme}")
        reject_symlink_components(args.config_home)
        targets = products(args.config_home)
        failures = 0
        changes = 0
        for product in targets:
            actions = (
                lambda: copy_scheme(product, args.scheme, dry_run),
                lambda: seed_selection(product, dry_run),
            )
            for action in actions:
                try:
                    message = action()
                except SeedError as error:
                    print(f"seed-jetbrains-colors: {product.name}: {error}", file=sys.stderr)
                    failures += 1
                    continue
                if message is None:
                    continue
                if not message.startswith("kept"):
                    changes += 1
                print(f"seed-jetbrains-colors: {product.name}: {message}")
        if not targets:
            print("seed-jetbrains-colors: no initialised JetBrains product directories")
        if dry_run:
            print(f"seed-jetbrains-colors: dry run, {changes} pending change(s)")
        else:
            print(
                f"seed-jetbrains-colors: {len(targets)} product(s), "
                f"{changes} change(s), {failures} skipped"
            )
        return 1 if failures else 0
    except (OSError, SeedError) as error:
        print(f"seed-jetbrains-colors: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
