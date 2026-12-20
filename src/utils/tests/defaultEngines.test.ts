import { describe, expect, test } from "vitest";
import { applyDefaultEngine, getDefaultEngine } from "@/utils/defaultEngines";

describe("default engine matrix", () => {
  test("fills only the selected variants and speeds", () => {
    const matrix = {
      standard: { blitz: "sf" },
      chess960: { rapid: "sf" },
    };

    const next = applyDefaultEngine(matrix, "fairy", ["chess960", "antichess"], [
      "bullet",
      "blitz",
    ]);

    expect(next).toEqual({
      standard: { blitz: "sf" },
      chess960: { rapid: "sf", bullet: "fairy", blitz: "fairy" },
      antichess: { bullet: "fairy", blitz: "fairy" },
    });
    expect(matrix).toEqual({
      standard: { blitz: "sf" },
      chess960: { rapid: "sf" },
    });
  });

  test("reads a stored default and treats blanks as unset", () => {
    const matrix = { standard: { blitz: "sf", rapid: "" } };
    expect(getDefaultEngine(matrix, "standard", "blitz")).toBe("sf");
    expect(getDefaultEngine(matrix, "standard", "rapid")).toBeNull();
    expect(getDefaultEngine(matrix, "atomic", "blitz")).toBeNull();
  });
});
