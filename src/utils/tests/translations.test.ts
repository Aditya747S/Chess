import { describe, expect, test } from "vitest";

type LocaleFile = { translation: Record<string, string> };

const locales = import.meta.glob<LocaleFile>("../../translation/*.json", {
  eager: true,
  import: "default",
});

const en = locales["../../translation/en-US.json"].translation;
const enKeys = Object.keys(en);

function placeholders(value: string): string[] {
  return [...value.matchAll(/\{\{\s*([\w.]+)/g)].map((match) => match[1]).sort();
}

const PLURAL_SUFFIX = /_(zero|one|two|few|many|other)$/;

describe("locale coverage", () => {
  for (const [path, file] of Object.entries(locales)) {
    if (path.endsWith("en-US.json")) continue;
    const name = path.split("/").pop();
    const translation = file.translation;

    test(`${name} has every en-US key`, () => {
      expect(enKeys.filter((key) => !(key in translation))).toEqual([]);
    });

    test(`${name} keeps the en-US placeholders`, () => {
      const mismatched = enKeys
        .filter((key) => key in translation)
        .filter((key) => {
          const expected = placeholders(en[key]);
          const actual = placeholders(translation[key]);
          // Plural categories differ per language: a category may legitimately
          // omit {{count}} ("one day" in Arabic), but it must never invent a
          // placeholder the source does not have.
          if (PLURAL_SUFFIX.test(key)) {
            return actual.some((placeholder) => !expected.includes(placeholder));
          }
          return expected.join(",") !== actual.join(",");
        });
      expect(mismatched).toEqual([]);
    });

    test(`${name} has no empty or placeholder values`, () => {
      const broken = Object.entries(translation)
        .filter(([, value]) => typeof value !== "string" || value.trim() === "")
        .map(([key]) => key);
      expect(broken).toEqual([]);
    });
  }
});
