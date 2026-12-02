#!/usr/bin/env python3
"""Merge managed One Dark CSS into Vesktop's Vencord QuickCSS file.

Vesktop stores its Vencord data under $XDG_CONFIG_HOME/vesktop (or
~/.config/vesktop). Vencord applies settings/quickCss.css only while the
"useQuickCss" renderer setting is enabled, so the seed refuses to write when an
initialized profile explicitly disables QuickCSS: editing files the running
client will not read would only hide the user's choice. The seed never creates
the settings directory and never rewrites settings.json; it only maintains one
marker block inside the existing QuickCSS file.
"""

import json
import os
from pathlib import Path
import stat
import sys
import tempfile

BEGIN = b"/* BEGIN nix-dotfiles managed Vesktop theme */"
END = b"/* END nix-dotfiles managed Vesktop theme */"


class SeedError(RuntimeError):
    pass


def reject_symlink_components(path: Path) -> None:
    """Check the lexical path, including existing ancestors, before resolving it."""
    absolute = Path(os.path.abspath(path))
    current = Path(absolute.anchor)
    for part in absolute.parts[1:]:
        current /= part
        if current.is_symlink():
            raise SeedError(f"Refusing symlink path: {current}")


def data_dir() -> Path:
    config_home = Path(os.environ.get("XDG_CONFIG_HOME", str(Path.home() / ".config")))
    return config_home / "vesktop"


def quick_css_enabled(settings_path: Path) -> bool:
    """Vencord defaults useQuickCss to true; an explicit false is authoritative."""
    try:
        raw = settings_path.read_text(encoding="utf-8")
    except OSError as error:
        raise SeedError(f"Cannot read {settings_path}: {error}") from error
    try:
        settings = json.loads(raw)
    except json.JSONDecodeError as error:
        raise SeedError(f"Cannot parse {settings_path}: {error}") from error
    if not isinstance(settings, dict):
        raise SeedError(f"Unexpected Vencord settings shape in {settings_path}")
    return settings.get("useQuickCss", True) is not False


def replace_block(old: bytes, content: bytes) -> bytes:
    begins, ends = old.count(BEGIN), old.count(END)
    if begins != ends or begins > 1:
        raise SeedError("Incomplete or duplicate managed theme markers; preserving the file")
    block = BEGIN + b"\n" + content.rstrip(b"\r\n") + b"\n" + END
    if begins:
        start = old.index(BEGIN)
        end_at = old.index(END)
        if end_at < start + len(BEGIN):
            raise SeedError("Reversed managed theme markers; preserving the file")
        return old[:start] + block + old[end_at + len(END) :]
    separator = b"" if not old else (b"" if old.endswith((b"\n", b"\r")) else b"\n")
    if old and not old.endswith((b"\n\n", b"\r\n\r\n")):
        separator += b"\n"
    return old + separator + block + b"\n"


def atomic_write(path: Path, content: bytes, mode: int | None) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    reject_symlink_components(path)
    fd, temp_name = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    temp = Path(temp_name)
    try:
        with os.fdopen(fd, "wb") as output:
            output.write(content)
            output.flush()
            os.fsync(output.fileno())
        os.chmod(temp, mode if mode is not None else 0o644)
        return temp
    except Exception:
        temp.unlink(missing_ok=True)
        raise


def main() -> int:
    if len(sys.argv) != 2:
        raise SeedError("usage: seed-vesktop-ui.py QUICK_CSS")
    source = Path(sys.argv[1])
    try:
        css = source.read_bytes()
    except OSError as error:
        raise SeedError(f"Cannot read Vesktop CSS {source}: {error}") from error
    if not css.strip():
        raise SeedError("Vesktop managed CSS is empty")

    root = data_dir()
    reject_symlink_components(root)
    settings_path = root / "settings" / "settings.json"
    if not settings_path.is_file():
        # The client has not initialized its Vencord settings here. Do not
        # invent a data directory; a later activation seeds the initialized one.
        print(f"Vencord settings not initialized under {root}; skipping Vesktop seed")
        return 0
    reject_symlink_components(settings_path)
    if not quick_css_enabled(settings_path):
        print("Vencord QuickCSS is disabled in settings.json; leaving the file untouched")
        return 0

    target = root / "settings" / "quickCss.css"
    reject_symlink_components(target)
    try:
        old = target.read_bytes() if target.exists() else b""
        mode = stat.S_IMODE(target.stat().st_mode) if target.exists() else None
    except OSError as error:
        raise SeedError(f"Cannot read {target}: {error}") from error
    new = replace_block(old, css)
    if new == old:
        return 0
    atomic_write(target, new, mode).replace(target)
    print(f"Ensured managed One Dark QuickCSS in {target}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, SeedError) as error:
        print(f"vesktop-ui-seed: {error}", file=sys.stderr)
        raise SystemExit(1)
