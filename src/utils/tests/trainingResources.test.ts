import { describe, expect, it } from "vitest";
import {
  getResourceExtension,
  getResourceFormatLabel,
  gmArchiveUrl,
  gmXgmFileName,
  isGmInstalled,
  isSupportedTrainingResource,
  parseGmList,
  parseGmManifest,
  TRAINING_RESOURCE_EXTENSIONS,
} from "@/utils/trainingResources";

describe("GM list parsing", () => {
  it("parses well-formed lines", () => {
    const entries = parseGmList(
      [
        "Abasov|Abasov, Nijat|118457|500|m|1995",
        "Abdumalik|Abdumalik, Zhansaya|193973|794|w|2000",
      ].join("\n"),
    );

    expect(entries).toEqual([
      {
        gm: "Abasov",
        name: "Abasov, Nijat",
        fileSize: 118457,
        games: 500,
        sex: "m",
        birthYear: 1995,
      },
      {
        gm: "Abdumalik",
        name: "Abdumalik, Zhansaya",
        fileSize: 193973,
        games: 794,
        sex: "w",
        birthYear: 2000,
      },
    ]);
  });

  it("handles CRLF, trims fields and tolerates a missing birth year", () => {
    const [entry] = parseGmList(" Adams | Adams, Michael | 748089 | 3365 | m | \r\n");
    expect(entry).toMatchObject({ gm: "Adams", name: "Adams, Michael", birthYear: null });
  });

  it("ignores malformed lines", () => {
    const entries = parseGmList(
      [
        "",
        "no separators here",
        "MissingName||100|10|m|1990",
        "BadSize|Bad Size|not-a-number|10|m|1990",
        "ZeroSize|Zero|0|10|m|1990",
        "BadGames|Bad Games|100|many|m|1990",
        "Ok|Ok, Player|100|10|m|1990",
      ].join("\n"),
    );

    expect(entries.map((entry) => entry.gm)).toEqual(["Ok"]);
  });
});

describe("bundled GM manifest", () => {
  const entry = {
    gm: "Carlsen",
    name: "Carlsen, Magnus",
    fileSize: 1234,
    games: 500,
    sex: "m",
    birthYear: 1990,
  };

  it("keeps well-formed entries", () => {
    expect(parseGmManifest({ version: 1, gms: [entry] })).toEqual([entry]);
  });

  it("drops malformed entries and bad roots", () => {
    expect(
      parseGmManifest({
        gms: [entry, { gm: "" }, null, "Carlsen", { ...entry, birthYear: "1990" }],
      }),
    ).toEqual([entry]);
    expect(parseGmManifest(null)).toEqual([]);
    expect(parseGmManifest({})).toEqual([]);
    expect(parseGmManifest({ gms: "Carlsen" })).toEqual([]);
  });
});

describe("GM files", () => {
  it("builds archive URLs and collection filenames", () => {
    expect(gmArchiveUrl("Abasov")).toMatch(/\/Abasov\.zip$/);
    expect(gmXgmFileName("Abasov")).toBe("Abasov.xgm");
  });

  it("treats a GM as installed only when the size matches", () => {
    expect(isGmInstalled(118457, 118457)).toBe(true);
    expect(isGmInstalled(118457, 100)).toBe(false);
    expect(isGmInstalled(118457, null)).toBe(false);
    expect(isGmInstalled(118457, undefined)).toBe(false);
  });
});

describe("native resource formats", () => {
  it("labels every allowed extension", () => {
    for (const extension of TRAINING_RESOURCE_EXTENSIONS) {
      expect(getResourceFormatLabel(`collection${extension.toUpperCase()}`)).toBeTruthy();
      expect(isSupportedTrainingResource(`collection${extension}`)).toBe(true);
    }
  });

  it("maps known formats and rejects unknown ones", () => {
    expect(getResourceExtension("games.PGN")).toBe(".pgn");
    expect(getResourceFormatLabel("games.pgn")).toBe("PGN games");
    expect(getResourceFormatLabel("book.dkv")).toBe("Opening book");
    expect(getResourceFormatLabel("readme.txt")).toBeNull();
    expect(getResourceExtension("no-extension")).toBeNull();
    expect(isSupportedTrainingResource("readme.txt")).toBe(false);
  });
});
