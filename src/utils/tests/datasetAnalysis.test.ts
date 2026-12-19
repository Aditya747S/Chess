import { describe, expect, it } from "vitest";
import {
  buildEngineUciOptions,
  estimateDatasetAnalysisTime,
  formatDuration,
  isGameAnalyzed,
  validateAnalysisResources,
  type SystemResources,
} from "../datasetAnalysis";

const system: SystemResources = {
  cpuCores: 8,
  totalRamMb: 16384,
  usableRamMb: 13107,
  source: "tauri",
};

describe("validateAnalysisResources", () => {
  it("accepts a balanced configuration", () => {
    const res = validateAnalysisResources(
      { coresPerAnalysis: 2, ramPerAnalysisMb: 512, parallelAnalyses: 2 },
      system,
    );
    expect(res.ok).toBe(true);
    expect(res.errors).toEqual([]);
    expect(res.totalCoresRequested).toBe(4);
    expect(res.totalRamRequestedMb).toBe(1024);
  });

  it("blocks when total CPU cores exceed available cores", () => {
    const res = validateAnalysisResources(
      { coresPerAnalysis: 4, ramPerAnalysisMb: 512, parallelAnalyses: 3 },
      system,
    );
    expect(res.ok).toBe(false);
    expect(res.errors[0]).toMatch(/12 CPU cores/i);
  });

  it("warns when using all available CPU cores", () => {
    const res = validateAnalysisResources(
      { coresPerAnalysis: 4, ramPerAnalysisMb: 512, parallelAnalyses: 2 },
      system,
    );
    expect(res.ok).toBe(true);
    expect(res.warnings.length).toBeGreaterThan(0);
  });

  it("blocks when total RAM exceeds safe usable RAM", () => {
    const res = validateAnalysisResources(
      { coresPerAnalysis: 1, ramPerAnalysisMb: 4096, parallelAnalyses: 4 },
      system,
    );
    expect(res.ok).toBe(false);
    expect(res.errors[0]).toMatch(/usable RAM/i);
  });

  it("blocks invalid minimum values", () => {
    const res = validateAnalysisResources(
      { coresPerAnalysis: 0, ramPerAnalysisMb: 8, parallelAnalyses: 0 },
      system,
    );
    expect(res.ok).toBe(false);
    expect(res.errors.length).toBeGreaterThanOrEqual(3);
  });
});

describe("estimateDatasetAnalysisTime", () => {
  it("scales down wall-clock time when running more parallel analyses", () => {
    const single = estimateDatasetAnalysisTime(100, 70, { t: "Time", c: 300 }, 1, 2);
    const quad = estimateDatasetAnalysisTime(100, 70, { t: "Time", c: 300 }, 4, 2);
    expect(quad.totalSeconds).toBeLessThan(single.totalSeconds / 3);
  });

  it("returns 0s for empty dataset", () => {
    const est = estimateDatasetAnalysisTime(0, 70, { t: "Depth", c: 14 }, 2, 2);
    expect(est.totalSeconds).toBe(0);
    expect(est.formatted).toBe("0s");
  });

  it("formats durations cleanly", () => {
    expect(formatDuration(45)).toBe("45s");
    expect(formatDuration(125)).toBe("2m 5s");
    expect(formatDuration(3720)).toBe("1h 2m");
    expect(formatDuration(90000)).toBe("1d 1h");
  });
});

describe("isGameAnalyzed", () => {
  it("detects games with stored [%eval] annotations", () => {
    expect(isGameAnalyzed("1. e4 { [%eval 0.28] } 1... e5 { [%eval 0.31] } *")).toBe(true);
    expect(isGameAnalyzed("1. e4 { [%eval #3] } *")).toBe(true);
    expect(isGameAnalyzed("1. e4 { [%eval -1.45,18] } *")).toBe(true);
  });

  it("returns false for plain unanalyzed games", () => {
    expect(isGameAnalyzed("1. e4 e5 2. Nf3 Nc6 *")).toBe(false);
    expect(isGameAnalyzed("1. e4 { [%clk 0:03:00] } 1... e5 *")).toBe(false);
  });
});

describe("buildEngineUciOptions", () => {
  it("overrides Threads and Hash without duplicating existing options", () => {
    const opts = buildEngineUciOptions(
      [
        { name: "Threads", value: 1 },
        { name: "Hash", value: 128 },
        { name: "MultiPV", value: 2 },
      ],
      4,
      1024,
    );
    expect(opts.filter((o) => o.name === "Threads")).toEqual([{ name: "Threads", value: "4" }]);
    expect(opts.filter((o) => o.name === "Hash")).toEqual([{ name: "Hash", value: "1024" }]);
    expect(opts.filter((o) => o.name === "MultiPV")).toEqual([{ name: "MultiPV", value: "2" }]);
  });
});
