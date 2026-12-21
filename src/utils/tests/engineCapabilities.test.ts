import { describe, expect, test } from "vitest";
import type { EngineConfig } from "@/bindings";
import { configSupportsVariant } from "@/utils/engineCapabilities";

const customEngine = (variants: string[]): EngineConfig => ({
  name: "Custom Engine",
  options: [
    {
      type: "combo",
      value: { name: "UCI_Variant", default: "chess", var: variants },
    },
  ],
});

describe("dynamic engine variant support", () => {
  test("standard and Chess960 work for any engine", () => {
    expect(configSupportsVariant(null, "standard")).toBe(true);
    expect(configSupportsVariant(null, "chess960")).toBe(true);
  });

  test("reads the engine's own UCI_Variant list", () => {
    const config = customEngine(["chess", "atomic", "crazyhouse"]);
    expect(configSupportsVariant(config, "atomic")).toBe(true);
    expect(configSupportsVariant(config, "crazyhouse")).toBe(true);
    expect(configSupportsVariant(config, "giveaway")).toBe(false);
    expect(configSupportsVariant(config, "threeCheck")).toBe(false);
  });

  test("matches engine aliases like giveaway for Antichess", () => {
    const config = customEngine(["chess", "giveaway", "3check"]);
    expect(configSupportsVariant(config, "antichess")).toBe(true);
    expect(configSupportsVariant(config, "threeCheck")).toBe(true);
  });

  test("handles engines without a UCI_Variant option", () => {
    const config: EngineConfig = {
      name: "Plain Engine",
      options: [
        { type: "spin", value: { name: "Threads", default: BigInt(1), min: BigInt(1), max: BigInt(128) } },
      ],
    };
    expect(configSupportsVariant(config, "atomic")).toBe(false);
    expect(configSupportsVariant(null, "atomic")).toBe(false);
  });

  test("a non-combo UCI_Variant option counts as support", () => {
    const config: EngineConfig = {
      name: "Odd Engine",
      options: [{ type: "string", value: { name: "UCI_Variant", default: "chess" } }],
    };
    expect(configSupportsVariant(config, "horde")).toBe(true);
  });
});
