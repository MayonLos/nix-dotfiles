#!/usr/bin/env python3
"""Offline fixture tests for resources/seed-colors.py.

Usage: test-seed.py <seed-colors.py> <OneDarkMayon.icls>

Builds a throwaway config home with one product directory per safety rule and
asserts the seeder's observable behaviour; no real IDE data is touched.
"""

import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

SEED = Path(sys.argv[1])
SCHEME = Path(sys.argv[2])
SCHEME_NAME = "OneDarkMayon"

failures = []


def check(condition, message):
    if not condition:
        failures.append(message)
        print(f"FAIL: {message}")


def run(env, *args):
    result = subprocess.run(
        [sys.executable, str(SEED), *args, str(env / "config")],
        capture_output=True,
        text=True,
        env={**os.environ, **({"DRY_RUN": "1"} if "--dry-run" in args else {})},
    )
    return result


def write(path: Path, data: str):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(data, encoding="utf-8")


def explicit_xml(name="One Dark Vivid"):
    return (
        "<application>\n"
        '  <component name="EditorColorsManagerImpl">\n'
        f'    <global_color_scheme name="{name}" />\n'
        "  </component>\n"
        '  <component name="Other">\n'
        '    <option name="keep" value="me" />\n'
        "  </component>\n"
        "</application>\n"
    )


def component_only_xml():
    return (
        "<application>\n"
        '  <component name="Other">\n'
        '    <option name="keep" value="me" />\n'
        "  </component>\n"
        "</application>\n"
    )


def snapshot(root: Path):
    result = {}
    for path in sorted(root.rglob("*")):
        if path.is_symlink():
            result[str(path)] = ("link", os.readlink(path))
        elif path.is_file():
            result[str(path)] = (
                "file",
                path.stat().st_mtime_ns,
                hashlib.sha256(path.read_bytes()).hexdigest(),
            )
        elif path.is_dir():
            result[str(path)] = ("dir",)
    return result


def main():
    with tempfile.TemporaryDirectory() as temporary:
        env = Path(temporary)
        config = env / "config"
        jetbrains = config / "JetBrains"
        environment = {**os.environ}

        # A: initialised, no selection file -> created.
        write(jetbrains / "A/options/editor.xml", "<application />\n")
        # B: explicit selection -> byte-identical.
        write(jetbrains / "B/options/colors.scheme.xml", explicit_xml())
        original_b = (jetbrains / "B/options/colors.scheme.xml").read_bytes()
        # C: application XML without the colour component -> inserted.
        write(jetbrains / "C/options/colors.scheme.xml", component_only_xml())
        # D: empty selection -> replaced.
        write(
            jetbrains / "D/options/colors.scheme.xml",
            '<application>\n  <component name="EditorColorsManagerImpl">\n'
            '    <global_color_scheme name="" />\n  </component>\n</application>\n',
        )
        # E: not initialised -> untouched.
        write(jetbrains / "E/README.txt", "no options directory\n")
        # F: colors directory is a symlink -> refused.
        outside = env / "outside"
        outside.mkdir()
        (jetbrains / "F/options").mkdir(parents=True)
        write(jetbrains / "F/options/editor.xml", "<application />\n")
        (jetbrains / "F/colors").symlink_to(outside)
        # G: existing user file with the managed name -> preserved.
        write(jetbrains / "G/options/editor.xml", "<application />\n")
        write(jetbrains / "G/colors/OneDarkMayon.icls", "user copy\n")
        original_g = (jetbrains / "G/colors/OneDarkMayon.icls").read_bytes()
        # H: colors.scheme.xml is a symlink -> refused, target untouched.
        target_h = env / "target-h.xml"
        target_h.write_text(explicit_xml("Islands Dark"), encoding="utf-8")
        (jetbrains / "H/options").mkdir(parents=True)
        (jetbrains / "H/options/colors.scheme.xml").symlink_to(target_h)
        # I: unparseable selection file -> byte-identical.
        write(jetbrains / "I/options/editor.xml", "<application />\n")
        write(jetbrains / "I/options/colors.scheme.xml", "<application><oops>\n")
        original_i = (jetbrains / "I/options/colors.scheme.xml").read_bytes()
        # K: colour component without a selection -> child inserted once.
        write(
            jetbrains / "K/options/colors.scheme.xml",
            '<application>\n  <component name="EditorColorsManagerImpl">\n'
            '    <option name="keep" value="me" />\n  </component>\n</application>\n',
        )
        # J: product directory symlink -> skipped.
        write(env / "elsewhere/options/editor.xml", "<application />\n")
        (jetbrains / "J").symlink_to(env / "elsewhere")

        result = run(env, str(SCHEME))
        check(result.returncode == 1, f"expected skipped-warning exit code, got {result.returncode}")
        check("refusing symlink" in result.stderr, "symlink refusal not reported")
        check("F" in result.stderr and "H" in result.stderr, "expected F and H refusals")

        scheme_bytes = SCHEME.read_bytes()
        for product in ("A", "B", "C", "D", "G", "I", "K"):
            target = jetbrains / product / "colors" / f"{SCHEME_NAME}.icls"
            if product == "G":
                check(target.read_bytes() == original_g, "G: user scheme overwritten")
            else:
                check(
                    target.exists() and target.read_bytes() == scheme_bytes,
                    f"{product}: scheme not installed",
                )

        check(
            (jetbrains / "B/options/colors.scheme.xml").read_bytes() == original_b,
            "B: explicit selection was rewritten",
        )
        check(
            (jetbrains / "I/options/colors.scheme.xml").read_bytes() == original_i,
            "I: unparseable file was rewritten",
        )
        check(target_h.read_text() == explicit_xml("Islands Dark"), "H: symlink target changed")
        check(not (jetbrains / "E/colors").exists(), "E: uninitialised product modified")
        check(not (jetbrains / "J/colors").exists(), "J: symlinked product modified")
        check(list(outside.iterdir()) == [], "F: symlinked colors directory written through")

        for product in ("A", "C", "D", "K"):
            path = jetbrains / product / "options/colors.scheme.xml"
            check(path.exists(), f"{product}: selection file missing")
            root = ET.fromstring(path.read_bytes())
            component = root.find("component[@name='EditorColorsManagerImpl']")
            check(component is not None, f"{product}: colour component missing")
            selection = component.find("global_color_scheme") if component is not None else None
            check(
                selection is not None and selection.get("name") == SCHEME_NAME,
                f"{product}: selection not seeded",
            )
        check(
            'name="keep"' in (jetbrains / "C/options/colors.scheme.xml").read_text(),
            "C: unrelated component lost",
        )
        check(
            'name="keep"' in (jetbrains / "B/options/colors.scheme.xml").read_text(),
            "B: unrelated component lost",
        )

        # Idempotent second activation: no writes at all.
        k_root = ET.fromstring((jetbrains / "K/options/colors.scheme.xml").read_bytes())
        k_components = k_root.findall("component[@name='EditorColorsManagerImpl']")
        check(len(k_components) == 1, "K: duplicate colour component")
        check(
            len(k_components[0].findall("global_color_scheme")) == 1,
            "K: duplicate or missing selection element",
        )
        check('name="keep"' in (jetbrains / "K/options/colors.scheme.xml").read_text(), "K: state lost")

        first = snapshot(jetbrains)
        second = run(env, str(SCHEME))
        check(second.returncode == 1, "second run should still report skipped symlinks")
        check(snapshot(jetbrains) == first, "second activation modified files")
        check(
            "0 change(s)" in second.stdout,
            f"second activation reported changes: {second.stdout}",
        )

        # A fresh, fully-initialised tree converges to an empty change set.
        clean = env / "clean"
        for product in ("A", "B", "C", "D", "K"):
            (clean / "JetBrains" / product / "options").mkdir(parents=True)
            (clean / "JetBrains" / product / "options/editor.xml").write_text(
                "<application />\n", encoding="utf-8"
            )
        (clean / "JetBrains/B/options/colors.scheme.xml").write_text(
            explicit_xml(), encoding="utf-8"
        )
        (clean / "JetBrains/K/options/colors.scheme.xml").write_text(
            component_only_xml(), encoding="utf-8"
        )
        first_run = subprocess.run(
            [sys.executable, str(SEED), str(SCHEME), str(clean)],
            capture_output=True,
            text=True,
            env=environment,
        )
        check(first_run.returncode == 0, f"clean first run failed: {first_run.stderr}")
        check(
            "0 change(s)" not in first_run.stdout,
            "clean first run should install the scheme",
        )
        clean_first = snapshot(clean)
        dry = subprocess.run(
            [sys.executable, str(SEED), str(SCHEME), str(clean)],
            capture_output=True,
            text=True,
            env={**environment, "DRY_RUN": "1"},
        )
        check(dry.returncode == 0, f"clean dry run failed: {dry.stderr}")
        check(snapshot(clean) == clean_first, "clean dry run wrote files")
        check("0 pending change(s)" in dry.stdout, "clean dry run not idempotent")
        second_run = subprocess.run(
            [sys.executable, str(SEED), str(SCHEME), str(clean)],
            capture_output=True,
            text=True,
            env=environment,
        )
        check(second_run.returncode == 0, f"clean second run failed: {second_run.stderr}")
        check(snapshot(clean) == clean_first, "clean second run modified files")
        check("0 change(s)" in second_run.stdout, "clean second run not idempotent")

        # No JetBrains directory at all is a normal no-op.
        empty = env / "empty"
        empty.mkdir()
        no_products = subprocess.run(
            [sys.executable, str(SEED), str(SCHEME), str(empty)],
            capture_output=True,
            text=True,
            env=environment,
        )
        check(no_products.returncode == 0, "missing JetBrains directory should be a no-op")
        check(list(empty.iterdir()) == [], "missing JetBrains directory was created")
        check(
            re.search(r"no initialised JetBrains product", no_products.stdout) is not None,
            "missing JetBrains directory not reported",
        )

    if failures:
        print(f"{len(failures)} fixture check(s) failed")
        return 1
    print("all color-scheme seed fixtures passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
