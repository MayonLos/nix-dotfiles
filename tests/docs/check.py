#!/usr/bin/env python3
"""Keep docs/ indexable: front matter, routing table entries, local links and stale text."""
import re
import sys
from pathlib import Path

root = Path(sys.argv[1])
docs = root / "docs"
errors = []
index = (docs / "README.md").read_text()
keys = ("summary", "read_when", "code", "checks")

# Words that must not appear in current docs: they name components removed on
# 2026-11-27 (mangobar/mako/fuzzel/... and the experimental sessions). A line
# is exempt when the same clause explicitly says the component is gone, fenced
# code blocks are skipped, and a whole section is exempt when its heading
# announces removed components.
REMOVED_COMPONENTS = [
    "mangobar",
    "mako",
    "swayosd",
    "fuzzel",
    "sweetbg",
    "matuwall",
    "swaylock",
    "swayidle",
    "cliphist",
    "wl-clip-persist",
    "umbriel",
    "luciole",
    "wetypex",
]
REMOVAL_WORDS = (
    "移除",
    "删除",
    "停用",
    "不再",
    "没有",
    "替换",
    "替代",
    "改用",
    "迁移",
    "换成",
    "原来",
    "早前",
    "此前",
    "曾经",
    "removed",
    "remove",
    "dropped",
    "replaced",
    "migrated",
    "retired",
    "no longer",
    "not installed",
    "not used",
    "unused",
)
REMOVAL_HEADING_WORDS = ("removed", "removal", "已移除", "已删除", "删除")
COMPONENT_PATTERNS = [
    (
        word,
        re.compile(r"(?<![A-Za-z0-9_])" + re.escape(word) + r"(?![A-Za-z0-9_])", re.IGNORECASE),
    )
    for word in REMOVED_COMPONENTS
]
STALE_STATUS = re.compile(r"本轮|未应用")
HEADING = re.compile(r"^(#{1,6})\s+(.*)$")
CLAUSE_SPLIT = re.compile(r"[，。；,;:!?]|(?<=\w)\.(?=\s)")


def exempt_clause(content: str, position: int) -> bool:
    """The component is only allowed when its own clause states the removal."""
    offset = 0
    for clause in CLAUSE_SPLIT.split(content):
        finish = offset + len(clause)
        if offset <= position <= finish:
            return any(word in clause.lower() for word in REMOVAL_WORDS)
        offset = finish + 1
    return False


for doc in sorted(docs.glob("*.md")):
    text = doc.read_text()
    match = re.match(r"---\n(.*?)\n---\n", text, re.S)
    if not match:
        errors.append(f"{doc.name}: missing front matter")
        continue
    fields = dict(
        line.split(": ", 1) for line in match.group(1).splitlines() if ": " in line
    )
    for key in keys:
        if key not in fields:
            errors.append(f"{doc.name}: missing {key}")
    for path in re.findall(r"[^\[\], ]+", fields.get("code", "")):
        # Local work state such as .work/ is intentionally not in the flake source.
        if not path.startswith(".work/") and not (root / path).exists():
            errors.append(f"{doc.name}: code path does not exist: {path}")
    if doc.name != "README.md" and f"]({doc.name})" not in index:
        errors.append(f"{doc.name}: not in the docs/README.md routing table")
    if doc.name != "README.md":
        for line, content in enumerate(text.splitlines(), 1):
            if STALE_STATUS.search(content):
                errors.append(f"{doc.name}:{line}: time-bound status belongs in docs/history/")

# Time-bound status is not allowed in the repository entry point either.
for line, content in enumerate((root / "README.md").read_text().splitlines(), 1):
    if STALE_STATUS.search(content):
        errors.append(f"README.md:{line}: time-bound status belongs in docs/history/")

# Stale component names in current (non-history) documentation.
component_sources = [
    root / "README.md",
    root / "AGENTS.md",
    *sorted(docs.rglob("*.md")),
    *sorted((root / "aspects").glob("**/README.md")),
]
for source in component_sources:
    rel = source.relative_to(root)
    if rel.parts[:2] == ("docs", "history"):
        continue
    skip_level = 0
    in_fence = False
    for line, content in enumerate(source.read_text().splitlines(), 1):
        if content.strip().startswith("```"):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        heading = HEADING.match(content)
        if heading:
            level = len(heading.group(1))
            if skip_level and level <= skip_level:
                skip_level = 0
            if not skip_level and any(
                word in heading.group(2).lower() for word in REMOVAL_HEADING_WORDS
            ):
                skip_level = level
            continue
        if skip_level:
            continue
        for word, pattern in COMPONENT_PATTERNS:
            for found in pattern.finditer(content):
                if exempt_clause(content, found.start()):
                    continue
                errors.append(
                    f"{rel}:{line}: references removed component '{word}' "
                    "(state that it is removed or rewrite the sentence)"
                )

# Local links must resolve. docs/history/ keeps archived text with historical
# paths, so it is excluded; feature READMEs are included so their links stay
# valid too.
link_sources = [
    root / "AGENTS.md",
    root / "README.md",
    *sorted(docs.glob("*.md")),
    *sorted((root / "aspects").glob("**/README.md")),
]
for source in link_sources:
    for target in re.findall(r"\]\(([^)#\s]+)(?:#[^)]*)?\)", source.read_text()):
        if re.match(r"[a-z]+:", target):
            continue
        if not (source.parent / target).exists():
            errors.append(f"{source.relative_to(root)}: broken link: {target}")

if errors:
    sys.exit("\n".join(errors))
