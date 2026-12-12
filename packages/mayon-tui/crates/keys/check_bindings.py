"""Compare the export against Umbriel's generated TOML, not another bind list."""
import collections
import json
import sys
import tomllib
from pathlib import Path


def split_chord(chord):
    """Split `Mod+Key` into the compositor's `modifiers,key` pair."""
    parts = chord.split("+")
    key = parts[-1]
    modifiers = "NONE" if len(parts) == 1 else "+".join(parts[:-1])
    return modifiers, key


def action_row(modifiers, key, action):
    """Render `modifiers,key,action,args` the way the session export does."""
    first, _, rest = action.partition(" ")
    if rest:
        return f"{modifiers},{key},{first},{rest}"
    return f"{modifiers},{key},{action}"


def rendered_rows(text):
    config = tomllib.loads(text)
    rows = []
    for chord, value in config["keybinds"].items():
        modifiers, key = split_chord(chord)
        if isinstance(value, dict):
            if "action" in value:
                rows.append(("default", "bind", action_row(modifiers, key, value["action"])))
            if "release" in value:
                rows.append(("default", "bindr", action_row(modifiers, key, value["release"])))
        else:
            rows.append(("default", "bind", action_row(modifiers, key, value)))
    return rows


def check(data_path, umbriel_path, listed_path):
    data = json.loads(Path(data_path).read_text())
    assert data["version"] == 1
    exported = [(row["mode"], row["kind"], row["raw"]) for row in data["bindings"]]
    actual = rendered_rows(Path(umbriel_path).read_text())
    assert collections.Counter(exported) == collections.Counter(actual), (
        "Umbriel/export mismatch",
        collections.Counter(actual) - collections.Counter(exported),
        collections.Counter(exported) - collections.Counter(actual),
    )
    listed = json.loads(Path(listed_path).read_text())
    assert collections.Counter(
        (row["mode"], row["kind"], row["raw"]) for row in listed
    ) == collections.Counter(actual)
    assert all(row["chord"] and row["description"] for row in listed)
    groups = {"窗口", "工作区", "应用", "TUI 工具", "截图", "媒体", "系统"}
    assert {row["group"] for row in listed} <= groups
    assert len({row["group"] for row in listed}) >= 5
    assert any(row[1] == "bindr" for row in actual)
    assert any("workspace-switch" in row[2] for row in actual)
    assert not any("Mango" in row[2] or "mango" in row[2] for row in actual)
    print(
        f"PASS: {len(actual)} bindings exactly match the generated Umbriel config "
        "and CLI output"
    )


if __name__ == "__main__":
    check(*sys.argv[1:])
