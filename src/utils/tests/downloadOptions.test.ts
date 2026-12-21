// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
// @ts-ignore
import { tmpdir } from "node:os";
// @ts-ignore
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
  buildLichessDownloadUrl,
  chessComGameMatches,
  DOWNLOAD_SPEEDS,
  type DownloadOptions,
  ensureVariantTag,
  isDownloadOptionsValid,
  lichessPerfTypes,
} from "@/utils/downloadOptions";
import { VARIANTS } from "@/utils/variants";

const ALL_VARIANTS = VARIANTS.map((variant) => variant.key);

function options(overrides: Partial<DownloadOptions> = {}): DownloadOptions {
  return {
    variants: ALL_VARIANTS,
    speeds: DOWNLOAD_SPEEDS,
    rated: true,
    casual: true,
    since: null,
    until: null,
    ...overrides,
  };
}

describe("lichess download filters", () => {
  it("covers every variant and speed by default", () => {
    const perfs = lichessPerfTypes(options());
    for (const perf of [
      "ultraBullet",
      "bullet",
      "blitz",
      "rapid",
      "classical",
      "correspondence",
      "chess960",
      "antichess",
      "atomic",
      "crazyhouse",
      "horde",
      "kingOfTheHill",
      "racingKings",
      "threeCheck",
    ]) {
      expect(perfs).toContain(perf);
    }
  });

  it("keeps variant games regardless of the speed selection", () => {
    expect(lichessPerfTypes(options({ variants: ["crazyhouse"], speeds: [] }))).toEqual([
      "crazyhouse",
    ]);
  });

  it("uses speeds for standard games", () => {
    expect(
      lichessPerfTypes(options({ variants: ["standard"], speeds: ["blitz", "bullet"] })),
    ).toEqual(["blitz", "bullet"]);
  });

  it("omits rated to download both, and sets it when only one is chosen", () => {
    const both = buildLichessDownloadUrl("https://lichess.org", "me", options());
    expect(both).not.toContain("rated=");

    const rated = buildLichessDownloadUrl("https://lichess.org", "me", options({ casual: false }));
    expect(rated).toContain("rated=true");

    const casual = buildLichessDownloadUrl("https://lichess.org", "me", options({ rated: false }));
    expect(casual).toContain("rated=false");
  });

  it("passes the date range through", () => {
    const url = buildLichessDownloadUrl(
      "https://lichess.org",
      "me",
      options({ since: 1000, until: 2000 }),
    );
    expect(url).toContain("since=1000");
    expect(url).toContain("until=2000");
  });

  it("builds Magnus Carlsen's variant-only URL", () => {
    const url = new URL(
      buildLichessDownloadUrl(
        "https://lichess.org",
        "DrNykterstein",
        options({ variants: ["crazyhouse"], speeds: [] }),
      ),
    );
    expect(url.pathname).toBe("/games/user/DrNykterstein");
    expect(url.searchParams.get("perfType")).toBe("crazyhouse");
    expect(url.searchParams.get("rated")).toBeNull();
  });
});

describe("chess.com download filters", () => {
  const game = {
    rules: "chess",
    time_class: "blitz",
    rated: true,
    end_time: 1_700_000_000,
  };

  it("filters rated and casual games", () => {
    expect(chessComGameMatches(game, options())).toBe(true);
    expect(chessComGameMatches(game, options({ rated: false }))).toBe(false);
    expect(chessComGameMatches({ ...game, rated: false }, options({ casual: false }))).toBe(false);
    expect(chessComGameMatches({ ...game, rated: false }, options())).toBe(true);
  });

  it("filters by variant and skips unsupported rules", () => {
    expect(
      chessComGameMatches({ ...game, rules: "crazyhouse" }, options({ variants: ["crazyhouse"] })),
    ).toBe(true);
    expect(
      chessComGameMatches({ ...game, rules: "crazyhouse" }, options({ variants: ["standard"] })),
    ).toBe(false);
    expect(chessComGameMatches({ ...game, rules: "bughouse" }, options())).toBe(false);
  });

  it("applies the time control to standard games only", () => {
    expect(
      chessComGameMatches({ ...game, time_class: "bullet" }, options({ speeds: ["blitz"] })),
    ).toBe(false);
    expect(
      chessComGameMatches(
        { ...game, rules: "crazyhouse", time_class: "bullet" },
        options({ speeds: ["blitz"] }),
      ),
    ).toBe(true);
  });

  it("applies the date range in milliseconds", () => {
    const playedAt = game.end_time * 1000;
    expect(chessComGameMatches(game, options({ since: playedAt + 1 }))).toBe(false);
    expect(chessComGameMatches(game, options({ until: playedAt - 1 }))).toBe(false);
    expect(chessComGameMatches(game, options({ since: playedAt, until: playedAt }))).toBe(true);
  });

  it("writes the filtered download to a temp file", () => {
    const games = [
      {
        meta: { rules: "chess", time_class: "blitz", rated: true, end_time: 1_700_000_000 },
        pgn: '[Event "Blitz"]\n\n1. e4 e5 1-0',
      },
      {
        meta: { rules: "crazyhouse", time_class: "blitz", rated: true, end_time: 1_700_000_100 },
        pgn: '[Event "Crazyhouse"]\n\n1. e4 e5 1-0',
      },
      {
        meta: { rules: "bughouse", time_class: "bullet", rated: true, end_time: 1_700_000_200 },
        pgn: '[Event "Bughouse"]\n\n1. e4 e5 1-0',
      },
    ];
    const dir = mkdtempSync(join(tmpdir(), "chess-download-"));
    try {
      const file = join(dir, "magnus_chesscom.pgn");
      const content = games
        .filter((g) =>
          chessComGameMatches(g.meta, options({ variants: ["crazyhouse"], speeds: [] })),
        )
        .map((g) => ensureVariantTag(g.pgn, g.meta.rules))
        .filter((pgn): pgn is string => pgn !== null)
        .join("\n\n");
      writeFileSync(file, content);

      const read = readFileSync(file, "utf8");
      expect(read).toContain('[Variant "Crazyhouse"]');
      expect(read).toContain("Crazyhouse");
      expect(read).not.toContain("Bughouse");
      expect(read).not.toContain("Blitz");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe("isDownloadOptionsValid", () => {
  it("requires at least one game kind and a variant", () => {
    expect(isDownloadOptionsValid(options())).toBe(true);
    expect(isDownloadOptionsValid(options({ rated: false, casual: false }))).toBe(false);
    expect(isDownloadOptionsValid(options({ variants: [] }))).toBe(false);
  });

  it("requires a speed for standard games but not for variants", () => {
    expect(isDownloadOptionsValid(options({ speeds: [] }))).toBe(false);
    expect(isDownloadOptionsValid(options({ variants: ["crazyhouse"], speeds: [] }))).toBe(true);
  });

  it("rejects an inverted date range", () => {
    expect(isDownloadOptionsValid(options({ since: 2000, until: 1000 }))).toBe(false);
  });
});
