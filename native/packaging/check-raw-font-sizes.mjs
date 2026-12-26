#!/usr/bin/env node
// Guardrail matching `ui::typography::audit_raw_font_sizes`:
// screens must use TextRole/Typography metrics, not raw numeric font sizes.
// Lines marked `typography-ok` are deliberate documented exceptions.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const targets =
  process.argv.length > 2
    ? process.argv.slice(2).map((arg) => resolve(process.cwd(), arg))
    : [join(root, "native/crates/app/src/gpui_app/screens")];
const needles = ["text_size(", "font_size(", "font_size:", "font-size:", "fontSize:"];

function walk(path, out) {
  if (!statSync(path, { throwIfNoEntry: false })) return;
  if (statSync(path).isDirectory()) {
    for (const entry of readdirSync(path)) walk(join(path, entry), out);
  } else if (path.endsWith(".rs") || path.endsWith(".css") || path.endsWith(".tsx") || path.endsWith(".ts")) {
    out.push(path);
  }
}

const files = [];
for (const target of targets) walk(target, files);

const findings = [];
for (const file of files) {
  const lines = readFileSync(file, "utf8").split("\n");
  lines.forEach((line, index) => {
    if (line.includes("typography-ok")) return;
    for (const needle of needles) {
      let offset = 0;
      while (true) {
        const column = line.indexOf(needle, offset);
        if (column < 0) break;
        const after = line.slice(column + needle.length);
        const endMatch = after.search(/[);,}]/);
        const scope = endMatch < 0 ? after : after.slice(0, endMatch);
        if (/[0-9]/.test(scope)) {
          findings.push({
            file: relative(root, file),
            line: index + 1,
            column: column + 1,
            snippet: line.trim(),
          });
        }
        offset = column + needle.length;
      }
    }
  });
}

if (findings.length > 0) {
  console.error(`raw font-size check failed (${findings.length}):`);
  for (const finding of findings) {
    console.error(`  - ${finding.file}:${finding.line}:${finding.column}: ${finding.snippet}`);
  }
  process.exit(1);
}
console.log(`raw font-size check passed: ${files.length} file(s) scanned`);
