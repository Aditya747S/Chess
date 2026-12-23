import { parseSan } from "chessops/san";
import { makeFen } from "chessops/fen";
import { beforeEach, describe, expect, test, vi } from "vitest";
import type { MoveAnalysis, NormalizedGame } from "@/bindings";
import { getPGN } from "@/utils/chess";
import { positionFromFen } from "@/utils/chessops";
import { query_games } from "@/utils/db";
import { moveAccuracy } from "@/utils/score";
import { createNode, defaultTree } from "@/utils/treeReducer";
import {
  DATASET_PAGE_SIZE,
  datasetBucketsIncludeVariants,
  type DatasetBucket,
  formatAnalysisMeta,
  gameSpeed,
  injectAnalysisIntoTree,
  matchesDatasetFilters,
  mergeAnalysisMeta,
  streamDatasetGames,
  stripAnalysisMeta,
  summarizeDatasetBuckets,
} from "@/utils/datasetAnalysis";

vi.mock("@/utils/db", () => ({ query_games: vi.fn() }));

const mockedQuery = vi.mocked(query_games);

const game = (id: number, overrides: Partial<NormalizedGame> = {}) =>
  ({ id, ...overrides }) as unknown as NormalizedGame;

async function collect(
  file: string,
  filter?: (game: NormalizedGame) => boolean,
  options?: Parameters<typeof streamDatasetGames>[2],
) {
  const games: NormalizedGame[] = [];
  const iterator = streamDatasetGames(file, filter, options);
  while (true) {
    const next = await iterator.next();
    if (next.done) break;
    games.push(next.value);
  }
  return games;
}

describe("streamDatasetGames", () => {
  beforeEach(() => mockedQuery.mockReset());

  test("pages through the database without loading it all at once", async () => {
    const firstPage = Array.from({ length: DATASET_PAGE_SIZE }, (_, i) => game(i + 1));
    mockedQuery
      .mockResolvedValueOnce({ data: firstPage, count: DATASET_PAGE_SIZE + 2 })
      .mockResolvedValueOnce({ data: [game(501), game(502)], count: DATASET_PAGE_SIZE + 2 });

    const games = await collect("dataset.duckdb");

    expect(games).toHaveLength(DATASET_PAGE_SIZE + 2);
    expect(mockedQuery).toHaveBeenCalledTimes(2);
    expect(mockedQuery.mock.calls[0][1].options).toMatchObject({
      page: 1,
      pageSize: DATASET_PAGE_SIZE,
      skipCount: false,
    });
    expect(mockedQuery.mock.calls[1][1].options).toMatchObject({ page: 2, skipCount: true });
  });

  test("stops after a short page", async () => {
    mockedQuery.mockResolvedValueOnce({ data: [game(1)], count: 1 });

    expect(await collect("dataset.duckdb")).toHaveLength(1);
    expect(mockedQuery).toHaveBeenCalledTimes(1);
  });

  test("filters streamed games", async () => {
    mockedQuery.mockResolvedValueOnce({
      data: [game(1), game(2), game(3)],
      count: 3,
    });

    expect((await collect("dataset.duckdb", (g) => g.id !== 2)).map((g) => g.id)).toEqual([
      1, 3,
    ]);
  });

  test("passes a date range to the query", async () => {
    mockedQuery.mockResolvedValueOnce({ data: [game(1)], count: 1 });

    await collect("dataset.duckdb", undefined, {
      startDate: "2024.01.01",
      endDate: "2024.12.31",
    });

    expect(mockedQuery.mock.calls[0][1]).toMatchObject({
      start_date: "2024.01.01",
      end_date: "2024.12.31",
    });
  });

  test("streams only the last N games, newest first", async () => {
    mockedQuery.mockResolvedValueOnce({
      data: [game(10), game(9), game(8)],
      count: 3,
    });

    expect(
      (await collect("dataset.duckdb", undefined, { lastN: 2 })).map((g) => g.id),
    ).toEqual([10, 9]);
    expect(mockedQuery.mock.calls[0][1].options).toMatchObject({
      sort: "date",
      direction: "desc",
    });
  });
});

describe("analysis metadata", () => {
  test("merges into a comment without duplicating on re-analysis", () => {
    const meta = formatAnalysisMeta({
      engine: "Stockfish 17",
      depth: 22,
      nodes: 1_234_567,
      nps: 250_000.4,
      multipv: 3,
      bestMove: "e2e4",
      bestCp: 40,
      playedCp: 34,
      cpLoss: 6,
      accuracy: 94.23,
      winChance: 52.34,
      wdl: [450, 400, 150],
    });
    expect(meta).toContain("[%wbEngine Stockfish 17]");
    expect(meta).toContain("[%wbDepth 22]");
    expect(meta).toContain("[%wbAccuracy 94.2]");
    expect(meta).toContain("[%wbWdl 450,400,150]");

    const once = mergeAnalysisMeta("A user comment", meta);
    const twice = mergeAnalysisMeta(once, meta);
    expect(twice).toBe(once);
    expect(stripAnalysisMeta(twice)).toBe("A user comment");
  });

  test("accuracy falls as the win chance drops", () => {
    expect(moveAccuracy(0, 0)).toBeCloseTo(100, 5);
    expect(moveAccuracy(200, -200)).toBeLessThan(moveAccuracy(0, 0));
  });

  test("writes the metadata into the played move and updates on re-analysis", () => {
    const tree = defaultTree();
    const [pos] = positionFromFen(tree.root.fen);
    const move = parseSan(pos!, "e4")!;
    pos!.play(move);
    tree.root.children.push(
      createNode({ fen: makeFen(pos!.toSetup()), move, san: "e4", halfMoves: 1 }),
    );

    const line = (cp: number, depth: number) => ({
      nodes: 1000,
      depth,
      score: { value: { type: "cp" as const, value: cp }, wdl: [400, 300, 300] as [number, number, number] },
      uciMoves: ["e2e4"],
      sanMoves: ["e4"],
      multipv: 1,
      nps: 500,
    });
    const analysis: MoveAnalysis[] = [
      { best: [line(20, 20)], novelty: false, is_sacrifice: false },
      { best: [line(10, 18)], novelty: false, is_sacrifice: false },
    ];

    const render = () =>
      getPGN(tree.root, {
        headers: tree.headers,
        glyphs: true,
        comments: true,
        variations: false,
        extraMarkups: true,
      });

    injectAnalysisIntoTree(tree.root, analysis, { showVariations: false, engineName: "Stockfish 17" });
    const pgn = render();
    expect(pgn).toContain("[%wbDepth 20]");
    expect(pgn).toContain("[%wbEngine Stockfish 17]");
    expect(pgn).toContain("[%wbBestSan e4]");
    expect(pgn).toContain("[%wbAccuracy");

    injectAnalysisIntoTree(tree.root, analysis, { showVariations: false, engineName: "Stockfish 17" });
    const twice = render();
    expect(twice.match(/\[%wbDepth/g)).toHaveLength(1);
  });
});

describe("dataset analysis filters", () => {
  test("classifies game speed from the time control", () => {
    expect(gameSpeed(game(1, { time_control: "60+0" }))).toBe("bullet");
    expect(gameSpeed(game(1, { time_control: "180+0" }))).toBe("blitz");
    expect(gameSpeed(game(1, { time_control: "600+5" }))).toBe("rapid");
    expect(gameSpeed(game(1, { time_control: "1800+0" }))).toBe("classical");
    expect(gameSpeed(game(1, { event: "Rated Correspondence game" }))).toBe(
      "correspondence",
    );
    // Game info wins over the raw time control.
    expect(gameSpeed(game(1, { event: "Rated Blitz game", time_control: "60+0" }))).toBe(
      "blitz",
    );
  });

  test("filters by variant group and speed", () => {
    const standard = game(1, { time_control: "300+0", other: { Variant: "Standard" } });
    const variant = game(2, { time_control: "300+0", other: { Variant: "Crazyhouse" } });

    expect(matchesDatasetFilters(standard, { variants: "standard", speeds: [] })).toBe(true);
    expect(matchesDatasetFilters(variant, { variants: "standard", speeds: [] })).toBe(false);
    expect(matchesDatasetFilters(variant, { variants: "variants", speeds: [] })).toBe(true);
    expect(matchesDatasetFilters(variant, { variants: "all", speeds: ["blitz"] })).toBe(true);
    expect(matchesDatasetFilters(standard, { variants: "all", speeds: ["rapid"] })).toBe(false);

    const chess960 = game(3, { other: { Variant: "Chess960" } });
    expect(matchesDatasetFilters(chess960, { variants: "variants", speeds: [] })).toBe(true);
    expect(matchesDatasetFilters(chess960, { variants: "standard", speeds: [] })).toBe(false);
  });

  test("summarizes buckets for the active filter", () => {
    const buckets = new Map<string, DatasetBucket>([
      ["standard|blitz", { games: 3, analyzed: 1, plies: 210 }],
      ["antichess|rapid", { games: 2, analyzed: 2, plies: 180 }],
    ]);

    expect(summarizeDatasetBuckets(buckets, { variants: "all", speeds: [] })).toEqual({
      totalGames: 5,
      alreadyAnalyzed: 3,
      avgPlies: 78,
    });
    expect(summarizeDatasetBuckets(buckets, { variants: "variants", speeds: [] })).toEqual({
      totalGames: 2,
      alreadyAnalyzed: 2,
      avgPlies: 90,
    });
    expect(datasetBucketsIncludeVariants(buckets, { variants: "standard", speeds: [] })).toBe(
      false,
    );
    expect(datasetBucketsIncludeVariants(buckets, { variants: "all", speeds: [] })).toBe(true);
  });
});
