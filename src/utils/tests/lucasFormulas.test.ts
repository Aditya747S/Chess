import { describe, expect, it } from "vitest";
import { LUCAS_FORMULAS, loadLucasFormulas } from "@/utils/lucasFormulas";

describe("loadLucasFormulas", () => {
  it("returns no formulas when the files are absent", async () => {
    const fetchStub = (async () => ({ ok: false, text: async () => "" })) as unknown as typeof fetch;
    await expect(loadLucasFormulas(fetchStub)).resolves.toEqual({});
  });

  it("returns no formulas when fetch itself fails", async () => {
    const fetchStub = (async () => {
      throw new Error("network");
    }) as unknown as typeof fetch;
    await expect(loadLucasFormulas(fetchStub)).resolves.toEqual({});
  });

  it("returns no formulas without fetch", async () => {
    await expect(loadLucasFormulas(undefined)).resolves.toEqual({});
  });

  it("loads the files that exist", async () => {
    const fetchStub = (async (url: string) => ({
      ok: url.endsWith("complexity.formula"),
      text: async () => "(xpie)",
    })) as unknown as typeof fetch;
    await expect(loadLucasFormulas(fetchStub)).resolves.toEqual({ complexity: "(xpie)" });
  });

  it("requests every shipped formula", async () => {
    const urls: string[] = [];
    const fetchStub = (async (url: string) => {
      urls.push(url);
      return { ok: false, text: async () => "" };
    }) as unknown as typeof fetch;
    await loadLucasFormulas(fetchStub);
    expect(urls).toHaveLength(LUCAS_FORMULAS.length);
    for (const name of LUCAS_FORMULAS) {
      expect(urls.some((url) => url.endsWith(`/${name}.formula`))).toBe(true);
    }
  });
});
