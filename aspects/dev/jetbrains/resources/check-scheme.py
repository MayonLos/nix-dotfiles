#!/usr/bin/env python3
"""Validate the generated OneDarkMayon.icls against the shared palette.

Usage: check-scheme.py <OneDarkMayon.icls> <expected.json>

expected.json is { "values": { token: "rrggbb"[aa] }, "palette": { role: "#rrggbb" } }
produced by scheme.nix. The check pins the structure the IDE needs (scheme root
attributes, <colors>/<attributes> sections), range-checks every colour value,
spot-checks the One Dark semantic mapping and ensures no literal or unresolved
colour survives outside the palette derivation.
"""

import json
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET

SCHEME = Path(sys.argv[1])
EXPECTED = json.loads(Path(sys.argv[2]).read_text())
VALUES = EXPECTED["values"]
PALETTE = EXPECTED["palette"]
COLOR_RE = re.compile(r"^(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$")
COLOR_PROPS = {"FOREGROUND", "BACKGROUND", "EFFECT_COLOR", "ERROR_STRIPE_COLOR"}
failures = []


def check(condition, message):
    if not condition:
        failures.append(message)
        print(f"FAIL: {message}")


def main():
    text = SCHEME.read_text(encoding="utf-8")
    check("@" not in re.sub(r'name="[^"]*"', "", text), "unresolved @token@ placeholder")
    check("#" not in text, "literal '#' colour in template output")
    root = ET.fromstring(text)
    check(root.tag == "scheme", f"root element is {root.tag}")
    check(root.get("name") == "OneDarkMayon", "scheme name")
    check(root.get("version") == "142", "scheme version")
    check(root.get("parent_scheme") == "Darcula", "parent scheme")

    colors = root.find("colors")
    attributes = root.find("attributes")
    check(colors is not None and attributes is not None, "missing colors/attributes")
    color_options = colors.findall("option") if colors is not None else []
    attr_options = attributes.findall("option") if attributes is not None else []
    check(len(color_options) >= 65, f"too few global colours: {len(color_options)}")
    check(len(attr_options) >= 190, f"too few text attributes: {len(attr_options)}")

    global_colors = {}
    for option in color_options:
        name, value = option.get("name"), option.get("value", "")
        check(bool(name), "global colour without a name")
        check(
            value == "" or COLOR_RE.fullmatch(value) is not None,
            f"invalid global colour {name}={value!r}",
        )
        global_colors[name] = value

    attrs = {}
    for option in attr_options:
        name = option.get("name")
        check(bool(name), "attribute without a name")
        value = option.find("value")
        props = {}
        if value is not None:
            for prop in value.findall("option"):
                prop_name, prop_value = prop.get("name"), prop.get("value")
                if prop_name in COLOR_PROPS:
                    check(
                        prop_value is not None and COLOR_RE.fullmatch(prop_value) is not None,
                        f"invalid colour {name}.{prop_name}={prop_value!r}",
                    )
                    props[prop_name] = prop_value
                elif prop_name in ("FONT_TYPE", "EFFECT_TYPE"):
                    check(
                        prop_value in ("0", "1", "2", "3", "4", "5"),
                        f"invalid {name}.{prop_name}={prop_value!r}",
                    )
        attrs[name] = props

    expected_colors = {
        "TEXT": {"FOREGROUND": VALUES["brightFg"], "BACKGROUND": VALUES["deep"]},
        "DEFAULT_KEYWORD": {"FOREGROUND": VALUES["purple"]},
        "DEFAULT_STRING": {"FOREGROUND": VALUES["green"]},
        "DEFAULT_VALID_STRING_ESCAPE": {"FOREGROUND": VALUES["cyan"]},
        "DEFAULT_NUMBER": {"FOREGROUND": VALUES["orange"]},
        "DEFAULT_CONSTANT": {"FOREGROUND": VALUES["orange"]},
        "DEFAULT_FUNCTION_DECLARATION": {"FOREGROUND": VALUES["blue"]},
        "DEFAULT_INSTANCE_METHOD": {"FOREGROUND": VALUES["blue"]},
        "DEFAULT_CLASS_NAME": {"FOREGROUND": VALUES["yellow"]},
        "DEFAULT_INTERFACE_NAME": {"FOREGROUND": VALUES["yellow"]},
        "DEFAULT_LINE_COMMENT": {"FOREGROUND": VALUES["muted"]},
        "DEFAULT_BLOCK_COMMENT": {"FOREGROUND": VALUES["muted"]},
        "DEFAULT_DOC_COMMENT_TAG": {"FOREGROUND": VALUES["purple"]},
        "DEFAULT_INSTANCE_FIELD": {"FOREGROUND": VALUES["red"]},
        "DEFAULT_OPERATION_SIGN": {"FOREGROUND": VALUES["cyan"]},
        "DEFAULT_CLASS_REFERENCE": {"FOREGROUND": VALUES["yellow"]},
        "BAD_CHARACTER": {"FOREGROUND": VALUES["red"]},
        "HYPERLINK_ATTRIBUTES": {"FOREGROUND": VALUES["blue"]},
        "SEARCH_RESULT_ATTRIBUTES": {"BACKGROUND": VALUES["searchBg"]},
        "TEXT_SEARCH_RESULT_ATTRIBUTES": {"BACKGROUND": VALUES["textSearchBg"]},
        "IDENTIFIER_UNDER_CARET_ATTRIBUTES": {"BACKGROUND": VALUES["identifierCaretBg"]},
        "MATCHED_BRACE_ATTRIBUTES": {"BACKGROUND": VALUES["matchedBraceBg"]},
        "UNMATCHED_BRACE_ATTRIBUTES": {"FOREGROUND": VALUES["red"]},
        "ERRORS_ATTRIBUTES": {"EFFECT_COLOR": VALUES["red"], "ERROR_STRIPE_COLOR": VALUES["red"]},
        "WARNING_ATTRIBUTES": {"EFFECT_COLOR": VALUES["yellow"]},
        "INFO_ATTRIBUTES": {"EFFECT_COLOR": VALUES["cyan"]},
        "DIFF_INSERTED": {"BACKGROUND": VALUES["diffInsertBg"]},
        "DIFF_DELETED": {"BACKGROUND": VALUES["diffDeleteBg"]},
        "DIFF_MODIFIED": {"BACKGROUND": VALUES["diffModifyBg"]},
        "DIFF_CONFLICT": {"BACKGROUND": VALUES["diffConflictBg"]},
        "CONSOLE_NORMAL_OUTPUT": {"FOREGROUND": VALUES["brightFg"]},
        "CONSOLE_ERROR_OUTPUT": {"FOREGROUND": VALUES["red"]},
        "CONSOLE_USER_INPUT": {"FOREGROUND": VALUES["green"]},
        "CONSOLE_BLUE_OUTPUT": {"FOREGROUND": VALUES["blue"]},
        "HTML_TAG_NAME": {"FOREGROUND": VALUES["red"]},
        "XML_ATTRIBUTE_NAME": {"FOREGROUND": VALUES["orange"]},
        "KOTLIN_SMART_CAST_VALUE": {"BACKGROUND": VALUES["smartCastBg"]},
        "INLAY_DEFAULT": {"BACKGROUND": VALUES["inlayBg"], "FOREGROUND": VALUES["inlayFg"]},
        "FOLDED_TEXT_ATTRIBUTES": {"BACKGROUND": VALUES["foldBg"]},
        "TODO_DEFAULT_ATTRIBUTES": {"FOREGROUND": VALUES["orange"]},
        "LINE_FULL_COVERAGE": {"FOREGROUND": VALUES["green"]},
        "LINE_NONE_COVERAGE": {"FOREGROUND": VALUES["red"]},
        "LINE_PARTIAL_COVERAGE": {"FOREGROUND": VALUES["yellow"]},
    }
    expected_global = {
        "CARET_COLOR": VALUES["blue"],
        "CARET_ROW_COLOR": VALUES["caretRow"],
        "SELECTION_BACKGROUND": VALUES["selection"],
        "SELECTION_FOREGROUND": VALUES["brightFg"],
        "LINE_NUMBERS_COLOR": VALUES["border"],
        "LINE_NUMBER_ON_CARET_ROW_COLOR": VALUES["blue"],
        "GUTTER_BACKGROUND": VALUES["deep"],
        "EDITOR_GUTTER_BACKGROUND": VALUES["deep"],
        "CONSOLE_BACKGROUND_KEY": VALUES["consoleBg"],
        "INDENT_GUIDE": VALUES["indentGuide"],
        "SELECTED_INDENT_GUIDE": VALUES["selectedIndentGuide"],
        "RIGHT_MARGIN_COLOR": VALUES["rightMargin"],
        "ERROR_HINT": VALUES["errorHintBg"],
        "INFORMATION_HINT": VALUES["informationHintBg"],
        "QUESTION_HINT": VALUES["questionHintBg"],
        "NOTIFICATION_BACKGROUND": VALUES["notificationBg"],
        "DIFF_SEPARATORS_BACKGROUND": VALUES["deep"],
        "ADDED_LINES_COLOR": VALUES["green"],
        "MODIFIED_LINES_COLOR": VALUES["orange"],
        "DELETED_LINES_COLOR": VALUES["red"],
        "TEARLINE_COLOR": VALUES["tearline"],
        "SELECTED_TEARLINE_COLOR": VALUES["selectedTearline"],
        "FOLDED_TEXT_BORDER_COLOR": VALUES["border"],
    }
    for name, props in expected_colors.items():
        check(name in attrs, f"missing attribute {name}")
        for prop, value in props.items():
            check(
                attrs.get(name, {}).get(prop) == value,
                f"{name}.{prop}: {attrs.get(name, {}).get(prop)!r} != {value!r}",
            )
    for name, value in expected_global.items():
        check(name in global_colors, f"missing global colour {name}")
        check(
            global_colors.get(name) == value,
            f"{name}: {global_colors.get(name)!r} != {value!r}",
        )

    # Every derived token is actually referenced, so a dead mapping fails loudly.
    occurrences = set(re.findall(r'value="([0-9a-fA-F]{6,8})"', text))
    for token, value in VALUES.items():
        check(
            value in occurrences,
            f"token {token} ({value}) not referenced by the rendered scheme",
        )

    # The palette is the only colour source: every colour role must appear
    # unchanged in the token map (derived tokens are mixes of these roles).
    for role in (
        "black",
        "bg",
        "surface",
        "selection",
        "border",
        "deep",
        "fg",
        "muted",
        "purple",
        "green",
        "orange",
        "blue",
        "yellow",
        "cyan",
        "red",
        "brightFg",
    ):
        check(role in VALUES, f"palette role {role} missing from token map")
        check(
            VALUES.get(role) == PALETTE.get(role, "").removeprefix("#"),
            f"palette role {role} not passed through",
        )

    if failures:
        print(f"{len(failures)} scheme check(s) failed")
        return 1
    print(
        f"OneDarkMayon.icls valid: {len(color_options)} global colours, "
        f"{len(attr_options)} attributes, {len(VALUES)} derived tokens"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
