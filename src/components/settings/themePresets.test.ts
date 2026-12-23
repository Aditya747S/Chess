import { expect, test } from "vitest";
import { addThemePreset, removeThemePreset, renameThemePreset } from "./themePresets";

test("theme preset helpers add, rename and remove by id", () => {
  const one = addThemePreset([], { name: "Midnight", accent: "#2563a8", scheme: "dark" }, "a");
  expect(one).toEqual([{ id: "a", name: "Midnight", accent: "#2563a8", scheme: "dark" }]);

  const two = addThemePreset(one, { name: "Day", accent: "#dc2626", scheme: "light" }, "b");
  expect(two.map((preset) => preset.name)).toEqual(["Midnight", "Day"]);

  const renamed = renameThemePreset(two, "a", "Night");
  expect(renamed.find((preset) => preset.id === "a")?.name).toBe("Night");

  expect(removeThemePreset(renamed, "b").map((preset) => preset.id)).toEqual(["a"]);
});
