#!/usr/bin/env python3
"""Inspection-only i18n audit for the native workspace.

Checks:
- all 19 shipped locales contain every en-US key (zero missing);
- placeholders match en-US (including plural-form union semantics);
- every translation key referenced by native Rust sources exists;
- every KeyAction id has a Settings.Keybinds.Actions.<ID> label.

Run: python3 native/packaging/check_i18n.py
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

EXPECTED_LOCALES = [
    "en-US", "en-GB", "pt-PT", "zh-CN", "ru-RU", "uk-UA", "be-BY", "nb-NO",
    "pl-PL", "es-ES", "it-IT", "fr-FR", "tr-TR", "ko-KR", "zh-TW", "de-DE",
    "cs-CZ", "ar-EG", "hi-IN",
]
PLURAL_SUFFIXES = ["zero", "one", "two", "few", "many", "other"]

# Test-only placeholders in ui::i18n unit tests; not runtime keys.
UI_TEST_FIXTURES = {
    "Missing.Key", "Unknown.Key", "Only.English", "Only.Local", "With.Var",
}
# Non-key dotted literals (assets, sample EPD ids, hostnames).
NON_KEYS = {"Chess.com", "WAC.001"}
NON_KEY_SUFFIXES = (
    ".png", ".jpg", ".xgm", ".bin", ".pgn", ".duckdb", ".wal", ".tmp", ".lkop",
    ".cp4", ".toml", ".rs", ".md", ".json", ".txt", ".svg", ".mp3", ".ogg",
    ".wav", ".flac", ".db3", ".fns", ".ini", ".str", ".lst", ".gamma",
)

KEY_RE = re.compile(r'"((?:online\.[a-z0-9_.]+)|(?:[A-Z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)+))"')
PLACEHOLDER_RE = re.compile(r"{{\s*-?\s*([^{}\s]+)\s*}}")


def placeholders(text: str) -> set[str]:
    return set(PLACEHOLDER_RE.findall(text))


def plural_base(key: str) -> str | None:
    for suffix in PLURAL_SUFFIXES:
        tail = f"_{suffix}"
        if key.endswith(tail):
            return key[: -len(tail)]
    return None


def load_catalogs(locales_dir: Path) -> dict[str, dict[str, str]]:
    return {
        path.stem: json.loads(path.read_text(encoding="utf-8"))["translation"]
        for path in sorted(locales_dir.glob("*.json"))
    }


def check_locales(catalogs: dict[str, dict[str, str]]) -> list[str]:
    errors: list[str] = []
    names = sorted(catalogs)
    if names != sorted(EXPECTED_LOCALES):
        errors.append(f"locale files {names} != expected {sorted(EXPECTED_LOCALES)}")
    english = catalogs.get("en-US")
    if english is None:
        return errors + ["missing en-US.json"]

    plural_bases = {plural_base(k) for k in english if plural_base(k)}
    base_placeholders: dict[str, set[str]] = {}
    for key, text in english.items():
        base = plural_base(key)
        if base:
            base_placeholders.setdefault(base, set()).update(placeholders(text))

    for name in EXPECTED_LOCALES:
        catalog = catalogs.get(name)
        if catalog is None:
            errors.append(f"{name}: missing locale file")
            continue
        missing = sorted(set(english) - set(catalog))
        if missing:
            errors.append(f"{name}: missing {len(missing)} en-US keys: {missing[:5]}")
        for key, en_text in english.items():
            if key not in catalog:
                continue
            base = plural_base(key)
            if base and base in plural_bases:
                continue
            if placeholders(en_text) != placeholders(catalog[key]):
                errors.append(f"{name}: placeholder mismatch for {key}")
        for base in plural_bases:
            allowed = base_placeholders[base]
            union: set[str] = set()
            for suffix in PLURAL_SUFFIXES:
                key = f"{base}_{suffix}"
                if key in catalog:
                    found = placeholders(catalog[key])
                    if not found <= allowed:
                        errors.append(f"{name}: extra placeholder in {key}")
                    union |= found
            if union != allowed:
                errors.append(f"{name}: plural placeholder union mismatch for {base}")
    return errors


def rust_files(root: Path) -> list[Path]:
    return [p for p in root.rglob("*.rs") if "target" not in p.parts]


def check_used_keys(root: Path, catalogs: dict[str, dict[str, str]]) -> list[str]:
    keys = set(catalogs["en-US"])

    def has_key(key: str) -> bool:
        return key in keys or any(f"{key}_{s}" in keys for s in PLURAL_SUFFIXES)

    errors: list[str] = []
    seen: dict[str, str] = {}
    for path in rust_files(root):
        rel = path.relative_to(root)
        for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            stripped = line.lstrip()
            if stripped.startswith("//"):
                continue
            for match in KEY_RE.finditer(line):
                key = match.group(1)
                if key in NON_KEYS or key in UI_TEST_FIXTURES:
                    continue
                if key.lower().endswith(NON_KEY_SUFFIXES):
                    continue
                if rel.as_posix() == "crates/ui/src/i18n.rs" and key == "Home.Personal.DrawCount":
                    continue
                if not has_key(key):
                    errors.append(f"{rel}:{lineno}: key {key} missing from en-US")
                seen.setdefault(key, f"{rel}:{lineno}")

    # KeyAction::id() values feed Settings.Keybinds.Actions.<id> in the app.
    keybinds = root / "crates/app/src/keybinds.rs"
    if keybinds.exists():
        text = keybinds.read_text(encoding="utf-8")
        for action_id in re.findall(r'Self::\w+ => "([A-Z0-9_]+)"', text):
            key = f"Settings.Keybinds.Actions.{action_id}"
            if key not in keys:
                errors.append(f"crates/app/src/keybinds.rs: missing {key} for {action_id}")
    return errors


def main() -> int:
    native = Path(__file__).resolve().parents[1]
    root = native / "crates"
    locales = root / "ui/locales"
    catalogs = load_catalogs(locales)
    errors = check_locales(catalogs) + check_used_keys(root, catalogs)
    if errors:
        print("\n".join(errors))
        return 1
    print(
        f"i18n OK: {len(catalogs)} locales, en-US={len(catalogs['en-US'])} keys, "
        "0 missing keys, all referenced keys present"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
