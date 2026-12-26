#!/usr/bin/env node
// Guardrail: every shipped locale has the en-US key set and placeholder parity,
// and every translation key used by native sources exists in en-US.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const localeDir = join(root, "native/crates/ui/locales");
const EXPECTED_LOCALES = [
  "en-US", "en-GB", "pt-PT", "zh-CN", "ru-RU", "uk-UA", "be-BY", "nb-NO",
  "pl-PL", "es-ES", "it-IT", "fr-FR", "tr-TR", "ko-KR", "zh-TW", "de-DE",
  "cs-CZ", "ar-EG", "hi-IN",
];
const KEY_PATTERN = /^[A-Z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)+$/;

function loadLocale(name) {
  const raw = JSON.parse(readFileSync(join(localeDir, `${name}.json`), "utf8"));
  if (!raw.translation || typeof raw.translation !== "object") {
    throw new Error(`${name}: missing "translation" object`);
  }
  for (const [key, value] of Object.entries(raw.translation)) {
    if (typeof value !== "string") {
      throw new Error(`${name}: non-string value for ${key}`);
    }
  }
  return raw.translation;
}

function placeholders(value) {
  const found = new Set();
  for (const match of value.matchAll(/\{\{\s*([A-Za-z0-9_.-]+)/g)) {
    found.add(match[1]);
  }
  return [...found].sort();
}

function sameSet(a, b) {
  return a.length === b.length && a.every((item, index) => item === b[index]);
}

const failures = [];
const files = readdirSync(localeDir)
  .filter((name) => name.endsWith(".json"))
  .map((name) => name.slice(0, -5))
  .sort();
const expectedSorted = [...EXPECTED_LOCALES].sort();
if (files.join(",") !== expectedSorted.join(",")) {
  failures.push(
    `locale files differ from the 19 shipped locales: expected ${expectedSorted.join(", ")}; got ${files.join(", ")}`,
  );
}

const en = loadLocale("en-US");
const enKeys = new Set(Object.keys(en));
for (const locale of EXPECTED_LOCALES) {
  const catalog = loadLocale(locale);
  const missing = [...enKeys].filter((key) => !(key in catalog));
  for (const key of missing) {
    failures.push(`${locale}: missing key ${key}`);
  }
  for (const [key, value] of Object.entries(catalog)) {
    const reference = en[key];
    if (!reference) {
      // Locale-specific plural forms (e.g. Arabic _zero/_one) may omit the
      // count variable; they must not invent variables absent from en-US.
      const baseKey = key.replace(/_(zero|one|two|few|many|other)$/, "");
      const baseReference = en[baseKey];
      if (!baseReference) continue;
      const allowed = new Set(placeholders(baseReference));
      const extra = placeholders(value).filter((name) => !allowed.has(name));
      if (extra.length > 0) {
        failures.push(
          `${locale}: unknown placeholder(s) for ${key}: {${extra.join(", ")}}`,
        );
      }
      continue;
    }
    const expected = placeholders(reference);
    const actual = placeholders(value);
    const pluralForm = /_(zero|one|two|few|many|other)$/.test(key);
    if (pluralForm) {
      const extra = actual.filter((name) => !expected.includes(name));
      if (extra.length > 0) {
        failures.push(
          `${locale}: unknown placeholder(s) for ${key}: {${extra.join(", ")}}`,
        );
      }
    } else if (!sameSet(expected, actual)) {
      failures.push(
        `${locale}: placeholder mismatch for ${key}: expected {${expected.join(", ")}}, got {${actual.join(", ")}}`,
      );
    }
  }
}

function walkRust(dir) {
  const out = [];
  if (!statSync(dir, { throwIfNoEntry: false })?.isDirectory()) return out;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkRust(path));
    else if (entry.name.endsWith(".rs")) out.push(path);
  }
  return out;
}

const used = new Map();
function note(key, file) {
  if (!KEY_PATTERN.test(key)) return;
  if (!used.has(key)) used.set(key, file);
}

// Key constants used by online/coach/app errors.
const keysRsPath = join(root, "native/crates/online/src/keys.rs");
const keysRs = readFileSync(keysRsPath, "utf8");
const keyConstants = new Map();
for (const match of keysRs.matchAll(
  /pub const ([A-Z0-9_]+):\s*&str\s*=\s*"([^"]+)";/g,
)) {
  keyConstants.set(match[1], match[2]);
  note(match[2], relative(root, keysRsPath));
}

const sourceRoots = [
  "native/crates/app/src",
  "native/crates/online/src",
  "native/crates/coach/src",
  "native/crates/trainer/src",
  "native/crates/tools/src",
].map((path) => join(root, path));

for (const sourceRoot of sourceRoots) {
  for (const file of walkRust(sourceRoot)) {
    const rel = relative(root, file);
    const text = readFileSync(file, "utf8");
    // Strip line comments so documentation examples do not count as usages.
    const code = text
      .split("\n")
      .map((line) => line.replace(/\/\/.*$/, ""))
      .join("\n");
    for (const match of code.matchAll(/\b(?:t|tr|translate|t_with)\s*\(\s*"([^"]+)"/g)) {
      note(match[1], rel);
    }
    for (const match of code.matchAll(
      /\b(?:t_locale|t_with_locale)\s*\(\s*[^,]+,\s*"([^"]+)"/g,
    )) {
      note(match[1], rel);
    }
    for (const match of code.matchAll(/[A-Za-z0-9_]*_key\s*:\s*"([^"]+)"/g)) {
      note(match[1], rel);
    }
    for (const match of code.matchAll(/keys::([A-Z0-9_]+)/g)) {
      if (keyConstants.has(match[1])) note(keyConstants.get(match[1]), rel);
    }
    if (rel.endsWith("shell_model.rs") || rel.endsWith("ribbon_icons.rs")) {
      for (const match of code.matchAll(/"([A-Z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)+)"/g)) {
        note(match[1], rel);
      }
    }
  }
}

function hasEnglishKey(key) {
  if (enKeys.has(key)) return true;
  return ["zero", "one", "two", "few", "many", "other"].some((suffix) =>
    enKeys.has(`${key}_${suffix}`),
  );
}

for (const [key, file] of [...used.entries()].sort()) {
  if (!hasEnglishKey(key)) failures.push(`missing translation key ${key} (used by ${file})`);
}

if (failures.length > 0) {
  console.error(`i18n check failed (${failures.length}):`);
  for (const failure of failures.slice(0, 500)) console.error(`  - ${failure}`);
  if (failures.length > 500) console.error(`  ... and ${failures.length - 500} more`);
  process.exit(1);
}
console.log(
  `i18n check passed: ${EXPECTED_LOCALES.length} locales, ${enKeys.size} en-US keys, ${used.size} used keys`,
);
