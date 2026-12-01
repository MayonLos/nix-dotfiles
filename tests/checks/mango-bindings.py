#!/usr/bin/env python3
"""Audit the evaluated Mango bindings for silently-ignored mistakes.

Mango logs unknown actions, conflicting chords and unknown key modes but keeps
running, so a typo only shows up as a dead shortcut. The audit re-states the
grammar the pinned compositor parses (chord, action, args), proves every rule
rejects a synthetic bad row before checking the real generated config, and
fails on any diagnostic.

Input is JSON written from the evaluated Home Manager settings:
  {"lists": [{"scope": "default", "kind": "bind", "rows": [...]}],
   "modes": ["common", "resize"]}
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

# Mango 0.19.4 dispatch actions used by this repository. A new action has to
# be added here deliberately; a typo is not a new action.
ACTIONS = frozenset(
    {
        "spawn",
        "focusdir",
        "move_client",
        "tagmon",
        "viewtoright",
        "viewtoleft",
        "overcircle",
        "tagtoright",
        "tagtoleft",
        "view",
        "tagsilent",
        "tag",
        "focusstack",
        "focuslast",
        "switcher",
        "toggleoverview",
        "togglejump",
        "toggle_special_tag",
        "tag_special_silent",
        "setkeymode",
        "incnmaster",
        "setmfact",
        "togglemaximizescreen",
        "togglefullscreen",
        "centerwin",
        "resizewin",
        "togglefloating",
        "switch_layout",
        "zoom",
        "togglegaps",
        "switch_proportion_preset",
        "minimized",
        "toggle_scratchpad",
        "toggle_named_scratchpad",
        "toggleglobal",
        "toggleoverlay",
        "sleep_monitor",
        "wakeup_monitor",
        "reload_config",
        "killclient",
        "moveresize",
    }
)
GESTURE_ACTIONS = frozenset(
    {"viewnext_have_client", "viewprev_have_client", "toggleoverview", "focusdir"}
)
GESTURE_DIRECTIONS = frozenset({"left", "right", "up", "down"})
GESTURE_FINGERS = frozenset({"3", "4"})
BARE_MODIFIERS = frozenset(
    {
        "Super_L",
        "Super_R",
        "Alt_L",
        "Alt_R",
        "Control_L",
        "Control_R",
        "Shift_L",
        "Shift_R",
        "Meta_L",
        "Meta_R",
    }
)
MODIFIER_NAMES = frozenset({"SUPER", "SHIFT", "CTRL", "ALT", "NONE"})
# Bare commands are feature-provided wrappers on the session PATH; everything
# else must be an absolute store path so a missing package is a build error.
BARE_COMMANDS = frozenset(
    {
        "workspace-files",
        "workspace-browser",
        "workspace-terminal",
        "herdr-terminal",
        "clashtui-mayon",
        "mayon-tools",
        "mark-shot",
        "ocr-region",
        "ocr-screen",
        "headset-mic",
    }
)
# The help renderer in mango/keybinds.nix splits fields on commas, so a comma
# inside a spawn command would corrupt the generated help text.
FORBIDDEN_IN_SPAWN = ","


def audit_spawn(scope: str, kind: str, row: str, command: str) -> list[str]:
    errors: list[str] = []
    if command == "":
        return [f"{scope}/{kind}: spawn without command: {row}"]
    if FORBIDDEN_IN_SPAWN in command:
        errors.append(f"{scope}/{kind}: comma inside spawn command breaks help: {row}")
    first = command.split(" ", 1)[0]
    if first.startswith("/"):
        if not first.startswith("/nix/store/"):
            errors.append(f"{scope}/{kind}: spawn target is not a store path: {row}")
        elif "/bin/" not in first and "/libexec/" not in first and "/sbin/" not in first:
            errors.append(f"{scope}/{kind}: spawn target has no executable directory: {row}")
    elif first not in BARE_COMMANDS:
        errors.append(f"{scope}/{kind}: spawn command unnamed by a feature: {row}")
    return errors


def audit_action(scope: str, kind: str, row: str, fields: list[str], modes: set[str]) -> list[str]:
    action = fields[2]
    if action not in ACTIONS:
        return [f"{scope}/{kind}: unknown action '{action}': {row}"]
    if action == "setkeymode":
        target = fields[3].strip() if len(fields) > 3 else ""
        if target not in modes and target != "default":
            return [f"{scope}/{kind}: setkeymode target '{target}' is not a key mode: {row}"]
    return []


def audit_list(scope: str, kind: str, rows: list[str], modes: set[str]) -> list[str]:
    errors: list[str] = []
    seen: dict[tuple[str, str], list[str]] = {}
    for row in rows:
        fields = row.split(",", 3)
        if kind == "gesturebind":
            if len(fields) < 4:
                errors.append(f"{scope}/{kind}: malformed gesture row: {row}")
                continue
            direction, fingers, action = fields[1].strip(), fields[2].strip(), fields[3].strip().split(",", 1)[0]
            if direction not in GESTURE_DIRECTIONS:
                errors.append(f"{scope}/{kind}: unknown gesture direction '{direction}': {row}")
            if fingers not in GESTURE_FINGERS:
                errors.append(f"{scope}/{kind}: unknown gesture finger count '{fingers}': {row}")
            if action not in GESTURE_ACTIONS:
                errors.append(f"{scope}/{kind}: unknown gesture action '{action}': {row}")
            continue
        if len(fields) < 3:
            errors.append(f"{scope}/{kind}: malformed row (needs chord and action): {row}")
            continue
        modifiers, key, action = fields[0].strip(), fields[1].strip(), fields[2].strip()
        chord = (modifiers, key)
        if key in BARE_MODIFIERS:
            errors.append(f"{scope}/{kind}: bare modifier binding: {row}")
        unknown_modifiers = [
            part for part in modifiers.split("+") if part.strip() not in MODIFIER_NAMES
        ]
        if unknown_modifiers:
            errors.append(
                f"{scope}/{kind}: unknown modifier {unknown_modifiers}: {row}"
            )
        errors.extend(audit_action(scope, kind, row, [modifiers, key, action] + fields[3:], modes))
        if action == "spawn":
            errors.extend(audit_spawn(scope, kind, row, fields[3] if len(fields) > 3 else ""))
        seen.setdefault(chord, []).append(row)
    for chord, duplicates in seen.items():
        if len(duplicates) > 1:
            errors.append(f"{scope}/{kind}: duplicate chord {chord[0]},{chord[1]}: {duplicates}")
    return errors


def audit_conflicts(lists: list[dict]) -> list[str]:
    """Mango treats a chord as conflicting when either binding is `common`."""
    errors: list[str] = []
    by_scope: dict[str, set[tuple[str, str]]] = {"common": set(), "default": set()}
    for entry in lists:
        scope = entry["scope"]
        if scope not in by_scope or entry["kind"].startswith("gesture"):
            continue
        for row in entry["rows"]:
            fields = row.split(",", 3)
            if len(fields) >= 2:
                by_scope[scope].add((fields[0].strip(), fields[1].strip()))
    for chord in sorted(by_scope["common"] & by_scope["default"]):
        errors.append(
            f"conflict: chord {chord[0]},{chord[1]} is bound in both common and default mode"
        )
    return errors


def self_test() -> list[str]:
    """Prove each rule rejects a bad input before auditing the real config."""
    failures: list[str] = []
    cases = [
        ("duplicate chord", "default", "bind", ["SUPER,Q,view,1", "SUPER,Q,view,2"], "duplicate chord"),
        ("bare modifier", "default", "bind", ["NONE,Super_L,spawn,/nix/store/x/bin/y"], "bare modifier"),
        ("unknown modifier", "default", "bind", ["SUPR,R,view,1"], "unknown modifier"),
        ("unknown action", "default", "bind", ["SUPER,Q,vieww,1"], "unknown action"),
        ("spawn comma", "default", "bind", ["SUPER,Q,spawn,foo --opt=a,b"], "comma inside spawn"),
        ("spawn relative", "default", "bind", ["SUPER,Q,spawn,foo/bar"], "unnamed by a feature"),
        ("unknown key mode", "default", "bind", ["SUPER,R,setkeymode,typo"], "is not a key mode"),
        ("gesture grammar", "default", "gesturebind", ["none,diagonal,9,viewnext_have_client"], "gesture"),
        ("malformed row", "default", "bind", ["SUPER"], "malformed row"),
    ]
    for name, scope, kind, rows, expected in cases:
        found = audit_list(scope, kind, rows, {"common", "resize"})
        if not any(expected in message for message in found):
            failures.append(f"self-test '{name}' did not report '{expected}': {found}")
    conflict = audit_conflicts(
        [
            {"scope": "default", "kind": "bind", "rows": ["SUPER,X,view,1"]},
            {"scope": "common", "kind": "bind", "rows": ["SUPER,X,view,2"]},
        ]
    )
    if not any("conflict" in message for message in conflict):
        failures.append(f"self-test 'cross-mode conflict' did not report a conflict: {conflict}")
    return failures


def main() -> int:
    data = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    lists = data["lists"]
    modes = set(data["modes"])
    errors = self_test()
    for entry in lists:
        errors.extend(audit_list(entry["scope"], entry["kind"], entry["rows"], modes))
    errors.extend(audit_conflicts(lists))
    rows = sum(len(entry["rows"]) for entry in lists)
    if errors:
        print("\n".join(errors))
        return 1
    print(
        f"mango bindings ok: {len(lists)} lists, {rows} rows, "
        f"{len(modes)} key modes, {len(ACTIONS)} known actions"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
