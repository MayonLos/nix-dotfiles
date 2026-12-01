#!/usr/bin/env python3
"""Offline, deterministic hygiene audit for the repository's sops secrets.

The scanner never decrypts anything. It checks that every file under
``secrets/`` is a sops-encrypted document, that the encrypted recipients are
covered by ``.sops.yaml``, that the declared secret keys are actually present,
and that no tracked file contains plaintext secret material. Runtime paths are
expected to stay on tmpfs; a declared path inside the Nix store is a failure.

``--self-test`` runs the same rules against temporary fixture trees, with both
a clean tree (must pass) and a dirty tree (must fail with every expected rule),
so the check cannot silently pass because a rule stopped matching.
"""
from __future__ import annotations

import json
import re
import sys
import tempfile
from pathlib import Path

SOPS_DIR = "secrets"
SOPS_CONFIG = ".sops.yaml"
SKIP_DIRS = {
    ".git",
    ".work",
    ".team",
    ".agents",
    ".codex",
    ".claude",
    ".vscode",
    "target",
}
BINARY_SUFFIXES = (
    ".png",
    ".jpg",
    ".jpeg",
    ".webp",
    ".gif",
    ".ico",
    ".icns",
    ".bmp",
    ".tif",
    ".tiff",
    ".avif",
    ".woff",
    ".woff2",
    ".ttf",
    ".otf",
    ".mp3",
    ".ogg",
    ".wav",
    ".flac",
    ".m4a",
    ".mp4",
    ".mkv",
    ".webm",
    ".pdf",
    ".zip",
    ".gz",
    ".xz",
    ".7z",
    ".sqlite",
    ".db",
    ".wasm",
)
MAX_TEXT_BYTES = 4 * 1024 * 1024

AGE_RECIPIENT = re.compile(r"age1[0-9a-z]{58}")
SOPS_METADATA = re.compile(r"^sops:\s*$", re.MULTILINE)
SOPS_MAC = re.compile(r"^\s+mac:\s*ENC\[", re.MULTILINE)
SOPS_RECIPIENT = re.compile(r"^\s+-?\s*recipient:\s+(age1[0-9a-z]{58})\s*$", re.MULTILINE)
SOPS_TOP_LEVEL = re.compile(r"^([A-Za-z0-9_.-]+):\s?(.*)$", re.MULTILINE)
SOPS_ENC_VALUE = "ENC["

PLAINTEXT_PATTERNS = [
    ("private-key", re.compile(r"-----BEGIN (?:[A-Z0-9]+ )?PRIVATE KEY-----")),
    ("age-secret-key", re.compile(r"AGE-SECRET-KEY-1[0-9A-Z]{20,}")),
    (
        "github-token",
        re.compile(r"\bgh[pousr]_[A-Za-z0-9]{30,}\b|\bgithub_pat_[A-Za-z0-9_]{30,}\b"),
    ),
    ("aws-access-key", re.compile(r"\bAKIA[0-9A-Z]{16}\b")),
    ("google-api-key", re.compile(r"\bAIza[0-9A-Za-z_-]{35}\b")),
    ("slack-token", re.compile(r"\bxox[abprs]-[A-Za-z0-9-]{10,}")),
    ("llm-api-key", re.compile(r"(?<![A-Za-z0-9])sk-[A-Za-z0-9]{20,}")),
    (
        "jwt",
        re.compile(r"\beyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{10,}\b"),
    ),
]
CREDENTIAL_URL = re.compile(r"[a-z][a-z0-9+.-]*://([^/\s:@]+):([^/\s@]+)@")
PLACEHOLDER_USERINFO = re.compile(
    r"(?i)^(user|username|pass|password|passwd|pwd|token|secret|key|u|p|"
    r"example|placeholder|redacted|changeme|<[^>]*>|\$\{[^}]*\}|%[a-z])$"
)
GENERIC_ASSIGNMENT = re.compile(
    r"(?i)(api[_-]?key|secret[_-]?key|access[_-]?token|client[_-]?secret|password|passwd)"
    r"[\"']?\s*[:=]\s*[\"']([^\"'\s]{16,})[\"']"
)
KEY_FILENAMES = {
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "credentials",
    "credentials.json",
}
KEY_SUFFIXES = (".pem", ".key", ".p12", ".pfx", ".agekey", ".jks", ".keystore")
ENV_FILE = re.compile(r"^\.env(\..+)?$")
ENV_FILE_ALLOWED_SUFFIXES = (".example", ".sample", ".template")


def error(rule: str, path: str, message: str, line: int | None = None) -> dict:
    entry = {"rule": rule, "path": path, "message": message}
    if line is not None:
        entry["line"] = line
    return entry


def line_of(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def iter_files(root: Path):
    for path in sorted(root.rglob("*")):
        rel_parts = path.relative_to(root).parts
        if any(part in SKIP_DIRS for part in rel_parts[:-1]):
            continue
        if path.name.startswith("result"):
            continue
        if path.is_file():
            yield path


def read_text(path: Path) -> str | None:
    try:
        if path.stat().st_size > MAX_TEXT_BYTES:
            return None
        if path.suffix.lower() in BINARY_SUFFIXES:
            return None
        data = path.read_bytes()
    except OSError:
        return None
    if b"\0" in data[:4096]:
        return None
    return data.decode("utf-8", errors="replace")


def filename_errors(rel: str) -> list[dict]:
    if rel == SOPS_DIR or rel.startswith(SOPS_DIR + "/"):
        return []
    name = rel.rsplit("/", 1)[-1]
    if name in KEY_FILENAMES or name.lower().endswith(KEY_SUFFIXES):
        return [
            error(
                "plaintext-key-file",
                rel,
                "key material belongs in the encrypted sops file, not the repository",
            )
        ]
    if ENV_FILE.match(name) and not name.endswith(ENV_FILE_ALLOWED_SUFFIXES):
        return [
            error(
                "plaintext-env-file",
                rel,
                "environment files belong in the encrypted sops file, not the repository",
            )
        ]
    return []


def plaintext_errors(rel: str, text: str) -> list[dict]:
    found: list[dict] = []
    for rule, pattern in PLAINTEXT_PATTERNS:
        for match in pattern.finditer(text):
            found.append(
                error(
                    "plaintext-secret",
                    rel,
                    f"matches the {rule} pattern; keep the value in secrets/*.yaml",
                    line_of(text, match.start()),
                )
            )
    for match in CREDENTIAL_URL.finditer(text):
        user, password = match.group(1), match.group(2)
        if PLACEHOLDER_USERINFO.match(user) or PLACEHOLDER_USERINFO.match(password):
            continue
        found.append(
            error(
                "plaintext-credential-url",
                rel,
                "URL embeds credentials; keep the URL in secrets/*.yaml",
                line_of(text, match.start()),
            )
        )
    for match in GENERIC_ASSIGNMENT.finditer(text):
        value = match.group(2)
        if (
            len(value) >= 16
            and re.search(r"[a-z]", value)
            and re.search(r"[A-Z]", value)
            and re.search(r"[0-9]", value)
        ):
            found.append(
                error(
                    "plaintext-generic-assignment",
                    rel,
                    "assignment looks like a plaintext secret; keep it in secrets/*.yaml",
                    line_of(text, match.start()),
                )
            )
    return found


def check_encrypted_file(path: Path, rel: str) -> tuple[list[dict], set[str], set[str]]:
    errors: list[dict] = []
    recipients: set[str] = set()
    keys: set[str] = set()
    text = read_text(path)
    if text is None:
        return [
            error("sops-file-binary", rel, "sops file must be a text document")
        ], recipients, keys
    if not SOPS_METADATA.search(text):
        errors.append(error("sops-metadata-missing", rel, "missing sops metadata block"))
    if not SOPS_MAC.search(text):
        errors.append(error("sops-mac-missing", rel, "missing encrypted sops MAC"))
    for match in SOPS_RECIPIENT.finditer(text):
        recipients.add(match.group(1))
    if not recipients:
        errors.append(
            error("sops-recipient-missing", rel, "no age recipient in the sops metadata")
        )
    for match in SOPS_TOP_LEVEL.finditer(text):
        key, value = match.group(1), match.group(2)
        if key == "sops":
            continue
        keys.add(key)
        if not value.startswith(SOPS_ENC_VALUE):
            errors.append(
                error(
                    "sops-plaintext-value",
                    rel,
                    f"top-level key '{key}' is not encrypted",
                    line_of(text, match.start()),
                )
            )
        if key.endswith("_unencrypted"):
            errors.append(
                error(
                    "sops-plaintext-key",
                    rel,
                    f"top-level key '{key}' opts out of encryption",
                    line_of(text, match.start()),
                )
            )
    for rule, pattern in PLAINTEXT_PATTERNS[:2]:
        for match in pattern.finditer(text):
            errors.append(
                error(
                    "sops-plaintext-value",
                    rel,
                    f"encrypted file contains the {rule} pattern",
                    line_of(text, match.start()),
                )
            )
    return errors, recipients, keys


def parse_sops_config(root: Path) -> tuple[set[str], list[dict]]:
    path = root / SOPS_CONFIG
    errors: list[dict] = []
    recipients: set[str] = set()
    text = read_text(path)
    if text is None:
        return recipients, [
            error("sops-config-missing", SOPS_CONFIG, "missing .sops.yaml")
        ]
    recipients = set(AGE_RECIPIENT.findall(text))
    if not recipients:
        errors.append(
            error("sops-config-missing", SOPS_CONFIG, "no age recipient configured")
        )
    if not re.search(r"(?m)^\s*(creation_rules|path_regex):", text):
        errors.append(
            error(
                "sops-config-missing",
                SOPS_CONFIG,
                "no creation rule maps secrets/ to the configured recipients",
            )
        )
    return recipients, errors


def audit(root: Path, expected: dict) -> dict:
    errors: list[dict] = []
    warnings: list[dict] = []

    config_recipients, config_errors = parse_sops_config(root)
    errors.extend(config_errors)

    sops_files = sorted(
        path
        for path in (root / SOPS_DIR).rglob("*")
        if path.is_file()
    ) if (root / SOPS_DIR).is_dir() else []
    if not sops_files:
        errors.append(error("sops-file-missing", SOPS_DIR, "no encrypted sops file"))

    encrypted_recipients: set[str] = set()
    encrypted_keys: set[str] = set()
    for path in sops_files:
        rel = path.relative_to(root).as_posix()
        file_errors, recipients, keys = check_encrypted_file(path, rel)
        errors.extend(file_errors)
        encrypted_recipients |= recipients
        encrypted_keys |= keys
    for recipient in sorted(encrypted_recipients - config_recipients):
        errors.append(
            error(
                "sops-unknown-recipient",
                SOPS_DIR,
                f"recipient {recipient} is not configured in {SOPS_CONFIG}",
            )
        )
    for recipient in sorted(config_recipients - encrypted_recipients):
        warnings.append(
            error(
                "sops-unused-recipient",
                SOPS_CONFIG,
                f"configured recipient {recipient} is not used by any encrypted file",
            )
        )

    expected_basename = expected.get("sopsFileBasename")
    if expected_basename and not any(path.name == expected_basename for path in sops_files):
        errors.append(
            error(
                "sops-file-missing",
                SOPS_DIR,
                f"configured sops file '{expected_basename}' is not tracked",
            )
        )

    for secret in expected.get("secrets", []):
        name = secret["name"]
        path = secret.get("path", "")
        if not path.startswith("/run/secrets/") or path.startswith("/nix/store"):
            errors.append(
                error(
                    "runtime-secret-path-in-store",
                    SOPS_DIR,
                    f"secret {name} must resolve to a /run tmpfs path",
                )
            )
        if secret.get("mode") != "0400":
            errors.append(
                error(
                    "runtime-secret-mode",
                    SOPS_DIR,
                    f"secret {name} must be declared with mode 0400",
                )
            )
        key = secret.get("key", name)
        if key not in encrypted_keys:
            errors.append(
                error(
                    "sops-key-missing",
                    SOPS_DIR,
                    f"declared sops key '{key}' is not present in the encrypted file",
                )
            )
    for template in expected.get("templates", []):
        path = template.get("path", "")
        if not path.startswith("/run/secrets/rendered/") or path.startswith("/nix/store"):
            errors.append(
                error(
                    "runtime-secret-path-in-store",
                    SOPS_DIR,
                    f"template {template.get('name')} must resolve under /run/secrets/rendered",
                )
            )
        if template.get("mode") != "0400":
            errors.append(
                error(
                    "runtime-secret-mode",
                    SOPS_DIR,
                    f"template {template.get('name')} must be declared with mode 0400",
                )
            )
    declared_keys = {secret.get("key", secret["name"]) for secret in expected.get("secrets", [])}
    for key in sorted(encrypted_keys - declared_keys):
        warnings.append(
            error(
                "sops-key-undeclared",
                SOPS_DIR,
                f"encrypted key '{key}' has no consumer declaration",
            )
        )

    plaintext_files = 0
    for path in iter_files(root):
        rel = path.relative_to(root).as_posix()
        errors.extend(filename_errors(rel))
        if rel == SOPS_DIR or rel.startswith(SOPS_DIR + "/"):
            continue
        text = read_text(path)
        if text is None:
            continue
        plaintext_files += 1
        errors.extend(plaintext_errors(rel, text))

    return {
        "root": root.name,
        "files_scanned": plaintext_files,
        "sops_files": [path.relative_to(root).as_posix() for path in sops_files],
        "sops_keys": sorted(encrypted_keys),
        "declared_secrets": sorted(secret["name"] for secret in expected.get("secrets", [])),
        "declared_templates": sorted(
            template["name"] for template in expected.get("templates", [])
        ),
        "errors": errors,
        "warnings": warnings,
    }


def clean_fixture(root: Path) -> None:
    recipient = "age1" + "q" * 58
    (root / SOPS_DIR).mkdir()
    (root / SOPS_CONFIG).write_text(
        "keys:\n"
        f"  - &host {recipient}\n"
        "creation_rules:\n"
        "  - path_regex: secrets/[^/]+\\.(yaml|json|env)$\n"
        "    key_groups:\n"
        "      - age:\n"
        f"          - {recipient}\n",
        encoding="utf-8",
    )
    (root / SOPS_DIR / "secrets.yaml").write_text(
        "demo: ENC[AES256_GCM,data:Zml4dHVyZQ==]\n"
        "sops:\n"
        "    age:\n"
        f"        - recipient: {recipient}\n"
        "    mac: ENC[AES256_GCM,data:Zml4dHVyZQ==]\n",
        encoding="utf-8",
    )
    (root / "README.md").write_text("# fixture\n", encoding="utf-8")


def dirty_fixture(root: Path) -> None:
    clean_fixture(root)
    unknown = "age1" + "z" * 58
    (root / SOPS_DIR / "plain.yaml").write_text(
        "api_key: fixture-value\n", encoding="utf-8"
    )
    (root / SOPS_DIR / "mixed.yaml").write_text(
        "extra: plaintext\n"
        "sops:\n"
        "    age:\n"
        f"        - recipient: {unknown}\n"
        "    mac: ENC[AES256_GCM,data:Zml4dHVyZQ==]\n",
        encoding="utf-8",
    )
    fake_token = "ghp_" + "A" * 36
    (root / "leak.nix").write_text(
        f'let token = "{fake_token}"; in token\n', encoding="utf-8"
    )
    (root / "id_rsa").write_text("not a real key\n", encoding="utf-8")
    credential_url = (
        "https://" + "alice" + ":" + "s3cr3tpass" + "@" + "example.com"
    )
    (root / "config.yaml").write_text(
        "url: " + json.dumps(credential_url) + "\n", encoding="utf-8"
    )
    # Build the assignment piecewise so this scanner never contains a literal
    # secret-looking assignment that would be flagged by its own rules.
    secret_value = "Zx9QwErTy1234567890"
    (root / "app.conf").write_text(
        "pass" + "word = " + json.dumps(secret_value) + "\n", encoding="utf-8"
    )


def self_test() -> None:
    expected = {
        "sopsFileBasename": "secrets.yaml",
        "secrets": [
            {
                "name": "demo",
                "key": "demo",
                "mode": "0400",
                "owner": "mayon",
                "path": "/run/secrets/demo",
            }
        ],
        "templates": [
            {
                "name": "nix-access-tokens.conf",
                "path": "/run/secrets/rendered/nix-access-tokens.conf",
                "mode": "0400",
            }
        ],
    }
    with tempfile.TemporaryDirectory(prefix="secrets-hygiene-") as temporary:
        root = Path(temporary)
        clean_fixture(root)
        clean_errors = audit(root, expected)["errors"]
        if clean_errors:
            sys.exit(
                "secrets-hygiene self-test: clean fixture failed: "
                + json.dumps(clean_errors, indent=2)
            )
    with tempfile.TemporaryDirectory(prefix="secrets-hygiene-dirty-") as temporary:
        root = Path(temporary)
        dirty_fixture(root)
        dirty_expected = json.loads(json.dumps(expected))
        dirty_expected["secrets"].append(
            {
                "name": "missing",
                "key": "missing",
                "mode": "0400",
                "owner": "mayon",
                "path": "/run/secrets/missing",
            }
        )
        rules = {entry["rule"] for entry in audit(root, dirty_expected)["errors"]}
    wanted = {
        "sops-metadata-missing",
        "sops-plaintext-value",
        "sops-unknown-recipient",
        "sops-key-missing",
        "plaintext-secret",
        "plaintext-key-file",
        "plaintext-credential-url",
        "plaintext-generic-assignment",
    }
    missing = wanted - rules
    if missing:
        sys.exit(
            "secrets-hygiene self-test: negative fixtures were not detected: "
            + ", ".join(sorted(missing))
        )


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        self_test()
        return 0
    if len(argv) != 3:
        sys.exit("usage: secrets-hygiene.py ROOT EXPECTED.json | --self-test")
    root = Path(argv[1])
    expected = json.loads(Path(argv[2]).read_text(encoding="utf-8"))
    report = audit(root, expected)
    for entry in report["errors"]:
        location = entry["path"]
        if "line" in entry:
            location = f"{location}:{entry['line']}"
        print(
            f"secrets-hygiene: {entry['rule']}: {location}: {entry['message']}",
            file=sys.stderr,
        )
    for entry in report["warnings"]:
        print(
            f"secrets-hygiene: warning: {entry['rule']}: {entry['path']}: {entry['message']}",
            file=sys.stderr,
        )
    if report["errors"]:
        return 1
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
