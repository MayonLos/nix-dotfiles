#!/usr/bin/env python3
"""Exercise the Vesktop QuickCSS seed and the rendered One Dark stylesheet."""

import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import tempfile
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("vesktop_seed", HERE / "seed-vesktop-ui.py")
SEED = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(SEED)

PALETTE_ALL = json.loads(os.environ["PALETTE_JSON"])
PALETTE = {
    name: value
    for name, value in PALETTE_ALL.items()
    if isinstance(value, str) and value.startswith("#")
}
MONO = PALETTE_ALL["fonts"]["mono"]
EXPECTED_VARIABLES = {
    "--background-base-lowest",
    "--background-base-lower",
    "--background-base-low",
    "--background-primary",
    "--background-secondary",
    "--background-modifier-hover",
    "--text-default",
    "--text-normal",
    "--text-muted",
    "--text-link",
    "--border-subtle",
    "--border-normal",
    "--border-focus",
    "--status-positive",
    "--status-danger",
    "--scrollbar-thin-thumb",
    "--brand-experiment",
    "--control-primary-background-default",
    "--control-primary-text-default",
    "--font-code",
}


def render(css: str) -> str:
    for role, value in PALETTE.items():
        css = css.replace(f"@{role}@", value)
    css = css.replace("@mono@", MONO)
    assert not re.search(r"@[A-Za-z][A-Za-z0-9]*@", css), "unresolved placeholder"
    return css


def assert_css_contract(css: str) -> None:
    assert "{" in css and css.count("{") == css.count("}"), "unbalanced CSS blocks"
    hexes = set(re.findall(r"#[0-9a-fA-F]{6}", css))
    palette_colors = {value for value in PALETTE.values()}
    assert hexes <= palette_colors, f"non-palette colors: {sorted(hexes - palette_colors)}"
    variables = set(re.findall(r"(--[a-z0-9-]+):", css))
    assert EXPECTED_VARIABLES <= variables, sorted(EXPECTED_VARIABLES - variables)
    assert ".theme-dark" in css and ".theme-light" in css
    assert MONO in css


def seed(home: Path, config: Path, css: Path) -> None:
    with (
        patch.dict(os.environ, {"HOME": str(home), "XDG_CONFIG_HOME": str(config)}),
        patch("sys.argv", [str(HERE / "seed-vesktop-ui.py"), str(css)]),
    ):
        SEED.main()


def expect_error(home: Path, config: Path, css: Path) -> None:
    try:
        seed(home, config, css)
    except SEED.SeedError:
        return
    raise AssertionError("Expected the seed to reject the fixture")


def write_settings(root: Path, settings: dict) -> Path:
    settings_dir = root / "settings"
    settings_dir.mkdir(parents=True)
    (settings_dir / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
    return settings_dir


def test_css_contract(css_path: Path) -> None:
    assert_css_contract(css_path.read_text(encoding="utf-8"))


def test_uninitialized_profile_is_skipped(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home, config = Path(tmp) / "home", Path(tmp) / "config"
        (config / "vesktop").mkdir(parents=True)
        seed(home, config, css)
        assert not (config / "vesktop" / "settings").exists()


def test_missing_quickcss_setting_defaults_enabled(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home, config = Path(tmp) / "home", Path(tmp) / "config"
        root = config / "vesktop"
        settings_dir = write_settings(root, {"enabledThemes": []})
        seed(home, config, css)
        content = (settings_dir / "quickCss.css").read_text(encoding="utf-8")
        assert SEED.BEGIN.decode() in content and SEED.END.decode() in content
        assert "--text-normal: #d7dae0;" in content
        # settings.json is user state and must stay byte-identical.
        assert json.loads((settings_dir / "settings.json").read_text(encoding="utf-8")) == {
            "enabledThemes": []
        }


def test_user_css_preserved_and_idempotent(css_artifact: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        css = Path(tmp) / "vesktop-quickcss.css"
        shutil.copyfile(css_artifact, css)
        home, config = Path(tmp) / "home", Path(tmp) / "config"
        root = config / "vesktop"
        settings_dir = write_settings(root, {"useQuickCss": True})
        quick = settings_dir / "quickCss.css"
        quick.write_text("/* my rules */\n.foo { color: red; }\n", encoding="utf-8")
        seed(home, config, css)
        first = quick.read_bytes()
        assert b"/* my rules */" in first
        assert b".foo { color: red; }" in first
        seed(home, config, css)
        assert quick.read_bytes() == first
        # A changed managed block replaces only itself, keeping user bytes.
        css.write_text(css.read_text(encoding="utf-8").replace("#d7dae0", "#d7dae1"), encoding="utf-8")
        seed(home, config, css)
        replaced = quick.read_text(encoding="utf-8")
        assert "/* my rules */" in replaced
        assert replaced.count(SEED.BEGIN.decode()) == 1
        assert "#d7dae1" in replaced and "#d7dae0" not in replaced


def test_disabled_quickcss_untouched(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home, config = Path(tmp) / "home", Path(tmp) / "config"
        settings_dir = write_settings(config / "vesktop", {"useQuickCss": False})
        seed(home, config, css)
        assert not (settings_dir / "quickCss.css").exists()


def test_invalid_markers_rejected(css: Path) -> None:
    for payload in (
        f"{SEED.BEGIN.decode()}\n",
        f"{SEED.END.decode()}\n{SEED.BEGIN.decode()}\n",
        f"{SEED.BEGIN.decode()}\n{SEED.END.decode()}\n{SEED.BEGIN.decode()}\n{SEED.END.decode()}\n",
    ):
        with tempfile.TemporaryDirectory() as tmp:
            home, config = Path(tmp) / "home", Path(tmp) / "config"
            settings_dir = write_settings(config / "vesktop", {"useQuickCss": True})
            quick = settings_dir / "quickCss.css"
            quick.write_text(payload, encoding="utf-8")
            expect_error(home, config, css)
            assert quick.read_text(encoding="utf-8") == payload


def test_malformed_settings_rejected(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home, config = Path(tmp) / "home", Path(tmp) / "config"
        settings_dir = write_settings(config / "vesktop", {})
        (settings_dir / "settings.json").write_text("{not json", encoding="utf-8")
        expect_error(home, config, css)


def test_symlinked_settings_dir_rejected(css: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        home, config = Path(tmp) / "home", Path(tmp) / "config"
        root = config / "vesktop"
        real = Path(tmp) / "real_settings"
        settings_dir = write_settings(real, {"useQuickCss": True})
        (root).mkdir(parents=True)
        (root / "settings").symlink_to(settings_dir)
        expect_error(home, config, css)


def main() -> int:
    template = Path(os.environ["VESKTOP_TEMPLATE"])
    source = template.read_text(encoding="utf-8")
    # The template must render with the declared palette, and the artifact the
    # seed actually receives must satisfy the same contract.
    assert_css_contract(render(source))
    rendered = Path(os.environ["VESKTOP_CSS"])
    assert_css_contract(rendered.read_text(encoding="utf-8"))
    test_css_contract(rendered)
    test_uninitialized_profile_is_skipped(rendered)
    test_missing_quickcss_setting_defaults_enabled(rendered)
    test_user_css_preserved_and_idempotent(rendered)
    test_disabled_quickcss_untouched(rendered)
    test_invalid_markers_rejected(rendered)
    test_malformed_settings_rejected(rendered)
    test_symlinked_settings_dir_rejected(rendered)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
