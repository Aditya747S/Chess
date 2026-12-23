import { describe, expect, it } from "vitest";
import { decodeHtmlEntities } from "@/utils/htmlEntities";

describe("decodeHtmlEntities", () => {
  it("decodes apostrophes in opening names", () => {
    expect(decodeHtmlEntities("Alekhine&#39;s Defence")).toBe("Alekhine's Defence");
    expect(decodeHtmlEntities("Bird&apos;s Defence")).toBe("Bird's Defence");
  });

  it("decodes named entities", () => {
    expect(decodeHtmlEntities("R&amp;D &lt;line&gt; &quot;quoted&quot;")).toBe(
      'R&D <line> "quoted"',
    );
    expect(decodeHtmlEntities("a&nbsp;b")).toBe("a\u00a0b");
  });

  it("decodes decimal and hexadecimal numeric entities", () => {
    expect(decodeHtmlEntities("&#65;&#66;")).toBe("AB");
    expect(decodeHtmlEntities("&#x41;&#x42;")).toBe("AB");
    expect(decodeHtmlEntities("&#x1F600;")).toBe("\u{1F600}");
  });

  it("leaves plain text and unknown or out-of-range entities alone", () => {
    expect(decodeHtmlEntities("Sicilian Defence")).toBe("Sicilian Defence");
    expect(decodeHtmlEntities("&unknown; &; &#xZZ; &#99999999;")).toBe(
      "&unknown; &; &#xZZ; &#99999999;",
    );
  });
});
