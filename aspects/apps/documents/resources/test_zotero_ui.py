#!/usr/bin/env python3
"""Exercise Zotero chrome seeding against isolated synthetic profiles."""

import importlib.util
import json
import os
from pathlib import Path
import re
import tempfile
from unittest.mock import patch

import tinycss2

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("zotero_seed", HERE / "seed-zotero-ui.py")
SEED = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(SEED)

PALETTE_ALL = json.loads(os.environ["PALETTE_JSON"])
PALETTE = {
    name: value
    for name, value in PALETTE_ALL.items()
    if isinstance(value, str) and value.startswith("#")
}
EXPECTED_VARIABLES = {
    "--color-background",
    "--color-sidepane",
    "--color-tabbar",
    "--color-toolbar",
    "--color-border",
    "--fill-primary",
    "--fill-secondary",
    "--accent-blue",
    "--accent-blue30",
    "--color-focus-border",
    "--selected-item-background",
    "--color-scrollbar",
    "--tag-blue",
    "--tag-red",
    "--tag-yellow",
}


def render(css: str) -> str:
    for role, value in PALETTE.items():
        css = css.replace(f"@{role}@", value)
    assert not re.search(r"@[A-Za-z][A-Za-z0-9]*@", css), "unresolved placeholder"
    return css


def assert_css_contract(css: str) -> None:
    rules = tinycss2.parse_stylesheet(css, skip_whitespace=True, skip_comments=True)
    assert all(rule.type != "error" for rule in rules), "invalid CSS"
    hexes = set(re.findall(r"#[0-9a-fA-F]{6}", css))
    palette_colors = set(PALETTE.values())
    assert hexes <= palette_colors, f"non-palette colors: {sorted(hexes - palette_colors)}"
    variables = set(re.findall(r"(--[a-z0-9-]+):", css))
    assert EXPECTED_VARIABLES <= variables, sorted(EXPECTED_VARIABLES - variables)
    assert "window," in css


def write_profile(root: Path, relative: bool = True) -> Path:
    profile = root / "kklh8lg7.default"
    profile.mkdir(parents=True)
    (root / "profiles.ini").write_text(
        "[Profile0]\nName=default\nIsRelative=1\nPath=kklh8lg7.default\nDefault=1\n"
        "[General]\nStartWithLastProfile=1\nVersion=2\n",
        encoding="utf-8",
    )
    return profile


def seed(home: Path, css: Path) -> None:
    with patch.dict(os.environ, {"HOME": str(home)}), patch(
        "sys.argv", [str(HERE / "seed-zotero-ui.py"), str(css)]
    ):
        SEED.main()


def expect_error(home: Path, css: Path) -> None:
    try:
        seed(home, css)
    except SEED.SeedError:
        return
    raise AssertionError("Expected the seed to reject the fixture")


def test_missing_profile_is_skipped(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp) / "home"
        home.mkdir()
        seed(home, css)
        assert not (home / ".zotero").exists()


def test_seed_creates_managed_blocks(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp) / "home"
        profile = write_profile(home / ".zotero" / "zotero")
        seed(home, css)
        chrome = (profile / "chrome" / "userChrome.css").read_text(encoding="utf-8")
        assert SEED.CSS_BEGIN.decode() in chrome and SEED.CSS_END.decode() in chrome
        assert "--color-background: #1e2228;" in chrome
        user_js = (profile / "user.js").read_text(encoding="utf-8")
        assert (
            'user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);'
            in user_js
        )
        # prefs.js is application-owned and never written.
        assert not (profile / "prefs.js").exists()
        state = (chrome, user_js)
        seed(home, css)
        assert state == (
            (profile / "chrome" / "userChrome.css").read_text(encoding="utf-8"),
            (profile / "user.js").read_text(encoding="utf-8"),
        )


def test_user_bytes_preserved(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp) / "home"
        profile = write_profile(home / ".zotero" / "zotero")
        (profile / "chrome").mkdir()
        (profile / "chrome" / "userChrome.css").write_text("/* mine */\n", encoding="utf-8")
        (profile / "user.js").write_text('user_pref("a.b", 1);\n', encoding="utf-8")
        seed(home, css)
        assert (profile / "chrome" / "userChrome.css").read_text(encoding="utf-8").startswith(
            "/* mine */\n"
        )
        user_js = (profile / "user.js").read_text(encoding="utf-8")
        assert 'user_pref("a.b", 1);' in user_js
        assert user_js.count(SEED.PREF_BEGIN.decode()) == 1


def test_explicit_pref_is_respected(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp) / "home"
        profile = write_profile(home / ".zotero" / "zotero")
        (profile / "prefs.js").write_text(
            'user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", false);\n',
            encoding="utf-8",
        )
        seed(home, css)
        user_js = (profile / "user.js").read_text(encoding="utf-8")
        assert "toolkit.legacyUserProfileCustomizations.stylesheets" not in user_js
        # The stylesheet is still managed; the user's pref decides whether it loads.
        assert (profile / "chrome" / "userChrome.css").is_file()


def test_invalid_markers_rejected(css: Path) -> None:
    for payload in (
        f"{SEED.CSS_BEGIN.decode()}\n",
        f"{SEED.CSS_END.decode()}\n{SEED.CSS_BEGIN.decode()}\n",
        f"{SEED.CSS_BEGIN.decode()}\n{SEED.CSS_END.decode()}\n" * 2,
        f"{SEED.PREF_BEGIN.decode()}\n",
    ):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp) / "home"
            profile = write_profile(home / ".zotero" / "zotero")
            (profile / "chrome").mkdir()
            if SEED.PREF_BEGIN.decode() in payload:
                target = profile / "user.js"
            else:
                target = profile / "chrome" / "userChrome.css"
            target.write_text(payload, encoding="utf-8")
            expect_error(home, css)
            assert target.read_text(encoding="utf-8") == payload


def test_symlinked_profile_rejected(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp) / "home"
        root = home / ".zotero" / "zotero"
        real = Path(tmp) / "real-profile"
        real.mkdir()
        root.mkdir(parents=True)
        (root / "profiles.ini").write_text(
            "[Profile0]\nName=default\nIsRelative=1\nPath=linked\nDefault=1\n",
            encoding="utf-8",
        )
        (root / "linked").symlink_to(real)
        expect_error(home, css)


def main() -> int:
    template = Path(os.environ["ZOTERO_TEMPLATE"])
    assert_css_contract(render(template.read_text(encoding="utf-8")))
    rendered = Path(os.environ["ZOTERO_CSS"])
    rendered_text = rendered.read_text(encoding="utf-8")
    assert_css_contract(rendered_text)
    css = rendered
    test_missing_profile_is_skipped(css)
    test_seed_creates_managed_blocks(css)
    test_user_bytes_preserved(css)
    test_explicit_pref_is_respected(css)
    test_invalid_markers_rejected(css)
    test_symlinked_profile_rejected(css)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
