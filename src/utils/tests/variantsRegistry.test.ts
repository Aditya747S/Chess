import { describe, expect, test } from "vitest";
import { positionFromFen } from "@/utils/chessops";
import { rulesFromVariant, VARIANTS, variantInfo } from "@/utils/variants";

describe("variant registry", () => {
  test("maps Lichess names and aliases to chessops rulesets", () => {
    expect(rulesFromVariant("Standard")).toBe("chess");
    expect(rulesFromVariant("Chess960")).toBe("chess");
    expect(rulesFromVariant("Giveaway")).toBe("antichess");
    expect(rulesFromVariant("Antichess")).toBe("antichess");
    expect(rulesFromVariant("Atomic")).toBe("atomic");
    expect(rulesFromVariant("Crazyhouse")).toBe("crazyhouse");
    expect(rulesFromVariant("King of the Hill")).toBe("kingofthehill");
    expect(rulesFromVariant("Racing Kings")).toBe("racingkings");
    expect(rulesFromVariant("Three-check")).toBe("3check");
    expect(rulesFromVariant("Horde")).toBe("horde");
  });

  test("every variant start position parses", () => {
    for (const variant of VARIANTS) {
      const [pos, error] = positionFromFen(variant.startFen(), variant.key);
      expect(error, variant.label).toBeNull();
      expect(pos, variant.label).not.toBeNull();
    }
  });

  test("marks which variants need a variant-capable engine", () => {
    expect(variantInfo("Giveaway").engine).toBe("variant");
    expect(variantInfo("Crazyhouse").engine).toBe("variant");
    expect(variantInfo("Chess960").engine).toBe("any");
    expect(variantInfo("Standard").engine).toBe("any");
  });
});
