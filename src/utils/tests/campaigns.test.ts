import { describe, expect, test } from "vitest";
import {
  buildCampaigns,
  buildEverestCampaign,
  buildMapCampaign,
  buildRailwayCampaign,
  campaignCompletion,
  ENGINE_FOLLOW_TOLERANCE_CP,
  ENGINE_FOLLOW_TRIES,
  enqueueWash,
  EVEREST_SEGMENTS,
  findCampaignNode,
  isNodeUnlocked,
  MAP_COUNTRIES,
  nextCampaignNode,
  parseEndingTasks,
  parseMateList,
  parsePuzzleTasks,
  RAILWAY_STATIONS,
  recordCampaignAttempt,
  recordWashCycle,
  WASH_CYCLES_REQUIRED,
  washRemaining,
  type CampaignProgress,
} from "@/utils/campaigns";

const MATE_FEN = "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1";
const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

describe("native readers", () => {
  test("parseMateList reads FEN,move segments and infers the side to move", () => {
    const text = ["6k1/5ppp/8/8/8/8/8/R6K,a1a8|4k3/8/8/8/8/8/1p6/4K3,b2b1q", "not a segment"].join(
      "\n",
    );
    const seeds = parseMateList(text);
    expect(seeds).toHaveLength(2);
    expect(seeds[0]).toEqual({ fen: MATE_FEN, solution: ["a1a8"] });
    // Placement-only FEN defaults to White, but the move is Black's, so turn flips.
    expect(seeds[1].fen.split(" ")[1]).toBe("b");
    expect(seeds[1].solution).toEqual(["b2b1q"]);
  });

  test("parseMateList honours the limit", () => {
    expect(
      parseMateList("6k1/5ppp/8/8/8/8/8/R6K,a1a8|6k1/5ppp/8/8/8/8/8/R6K,a1a8", 1),
    ).toHaveLength(1);
  });

  test("parseEndingTasks keeps playable lines and resolves alternatives", () => {
    const text = [
      "[M3]",
      `${MATE_FEN}|Blackpool|a1a8`,
      `${MATE_FEN}|Alternatives|a1a8-a1a7`,
      `${MATE_FEN}|No moves`,
    ].join("\n");
    const seeds = parseEndingTasks(text);
    expect(seeds.map((seed) => seed.label)).toEqual(["Blackpool", "Alternatives"]);
    expect(seeds[1].solution).toEqual(["a1a8"]);
  });

  test("parsePuzzleTasks converts the PGN solution to UCI", () => {
    const seeds = parsePuzzleTasks(`${MATE_FEN}|Back rank|1. Ra8#|mate`);
    expect(seeds).toHaveLength(1);
    expect(seeds[0].solution).toEqual(["a1a8"]);
    expect(parsePuzzleTasks("garbage")).toEqual([]);
  });
});

describe("campaign builders", () => {
  const mates = parseMateList(
    Array.from({ length: 12 }, () => "6k1/5ppp/8/8/8/8/8/R6K,a1a8").join("|"),
  );
  const endings = parseEndingTasks(
    Array.from({ length: 12 }, () => `${MATE_FEN}|Line|a1a8`).join("\n"),
  );

  test("the map is a country grid that unlocks neighbours", () => {
    const map = buildMapCampaign(mates, endings);
    expect(map.nodes).toHaveLength(MAP_COUNTRIES.length);
    expect(map.nodes[0].prerequisites).toEqual([]);
    expect(map.nodes[1].prerequisites).toEqual(["map-0"]);
    // First country of the second row hangs off the first of the row above.
    expect(map.nodes[4].prerequisites).toEqual(["map-0"]);
    expect(isNodeUnlocked(map.nodes[1], {})).toBe(false);
    expect(isNodeUnlocked(map.nodes[1], { "map-0": { done: true, attempts: 1, best: 100 } })).toBe(
      true,
    );
    expect(map.nodes.map((node) => node.task.kind).slice(0, 4)).toEqual([
      "puzzle",
      "ending",
      "puzzle",
      "ending",
    ]);
  });

  test("the railway has five stations alternating tactic, ending and opening", () => {
    const railway = buildRailwayCampaign(
      [{ fen: MATE_FEN, solution: ["a1a8"] }],
      [{ fen: MATE_FEN, solution: ["a1a8"] }],
      [{ level: 1, moves: ["e2e4", "e7e5", "g1f3", "b8c6"] }],
    );
    expect(railway.nodes).toHaveLength(RAILWAY_STATIONS.length);
    expect(railway.nodes.map((node) => node.task.kind)).toEqual([
      "puzzle",
      "ending",
      "opening",
      "puzzle",
      "ending",
    ]);
    expect(railway.nodes[1].prerequisites).toEqual(["railway-0"]);
    expect(railway.nodes[2].task.solution).toEqual(["b8c6"]);
  });

  test("a missing task pool never leaves later stations locked behind a gap", () => {
    const railway = buildRailwayCampaign(
      [{ fen: MATE_FEN, solution: ["a1a8"] }],
      [],
      [{ level: 1, moves: ["e2e4", "e7e5", "g1f3"] }],
    );
    expect(railway.nodes.length).toBeGreaterThan(1);
    for (const node of railway.nodes.slice(1)) {
      expect(railway.nodes.some((entry) => entry.id === node.prerequisites[0])).toBe(true);
    }
  });

  test("Everest has twelve engine-follow segments with tolerance and tries", () => {
    const everest = buildEverestCampaign(
      [
        {
          level: 1,
          moves: Array.from({ length: 20 }, (_, i) =>
            i % 2 === 0
              ? ["e2e4", "g1f3", "f1c4"][(i / 2) % 3]
              : ["e7e5", "b8c6", "f8c5"][((i - 1) / 2) % 3],
          ),
        },
      ],
      endings,
    );
    expect(everest.nodes).toHaveLength(EVEREST_SEGMENTS.length);
    for (const node of everest.nodes) {
      expect(node.task.kind).toBe("engineFollow");
      expect(node.task.toleranceCp).toBe(ENGINE_FOLLOW_TOLERANCE_CP);
      expect(node.task.maxTries).toBe(ENGINE_FOLLOW_TRIES);
      expect(node.task.solution.length).toBeGreaterThan(0);
    }
    expect(everest.nodes[1].prerequisites).toEqual(["everest-0"]);
  });

  test("Everest prefers the real tour data when the .str files are available", () => {
    const everestText =
      "[{'TOURNEY': 'Test Open', 'GAMES': [{'LABELS': [['White', 'A'], ['Black', 'B']], 'XPV': 'FVn^@Osd'}]}]";
    const set = buildCampaigns({
      mateTexts: [],
      endingTexts: [],
      tacticTexts: [],
      openingText: "",
      everestTexts: [everestText],
    });
    expect(set.everest.nodes).toHaveLength(EVEREST_SEGMENTS.length);
    expect(set.everest.nodes[0].task.solution.length).toBeGreaterThan(0);
  });

  test("buildCampaigns returns all four campaigns", () => {
    const set = buildCampaigns({
      mateTexts: ["6k1/5ppp/8/8/8/8/8/R6K,a1a8"],
      endingTexts: [`[M3]\n${MATE_FEN}|Line|a1a8`],
      tacticTexts: [`${MATE_FEN}|Tactic|1. Ra8#`],
      openingText: "1|e2e4 e7e5 g1f3 b8c6",
    });
    expect(Object.keys(set)).toEqual(["map", "railway", "everest", "washer"]);
    expect(set.washer.nodes.length).toBeGreaterThan(0);
    expect(set.washer.nodes.every((node) => node.task.solution.length > 0)).toBe(true);
  });

  test("the opening start position is legal", () => {
    const railway = buildRailwayCampaign([], [], [{ level: 1, moves: ["e2e4", "e7e5", "g1f3"] }]);
    const opening = railway.nodes.find((node) => node.task.kind === "opening");
    expect(opening?.task.fen).not.toBe(START);
    expect(opening?.task.solution).toEqual(["g1f3"]);
  });
});

describe("progress", () => {
  const set = buildCampaigns({
    mateTexts: ["6k1/5ppp/8/8/8/8/8/R6K,a1a8"],
    endingTexts: [`[M3]\n${MATE_FEN}|Line|a1a8`],
    tacticTexts: [`${MATE_FEN}|Tactic|1. Ra8#`],
    openingText: "1|e2e4 e7e5 g1f3 b8c6",
  });
  const map = set.map;

  test("records attempts, keeps the best score and never un-dones a node", () => {
    let progress: CampaignProgress = {};
    progress = recordCampaignAttempt(progress, "map-0", false, 2);
    expect(progress["map-0"]).toEqual({ done: false, attempts: 1, best: 0 });
    progress = recordCampaignAttempt(progress, "map-0", true, 1);
    expect(progress["map-0"]).toEqual({ done: true, attempts: 2, best: 80 });
    progress = recordCampaignAttempt(progress, "map-0", false, 5);
    expect(progress["map-0"]).toEqual({ done: true, attempts: 3, best: 80 });
  });

  test("Continue picks the first unlocked unfinished node", () => {
    let progress: CampaignProgress = {};
    expect(nextCampaignNode(map, progress)?.id).toBe("map-0");
    expect(nextCampaignNode(map, progress)?.id).not.toBe("map-1");
    progress = recordCampaignAttempt(progress, "map-0", true, 0);
    expect(nextCampaignNode(map, progress)?.id).toBe("map-1");
  });

  test("completion counts done nodes", () => {
    expect(campaignCompletion(map, {})).toBe(0);
    const all = Object.fromEntries(
      map.nodes.map((node) => [node.id, { done: true, attempts: 1, best: 100 }]),
    );
    expect(campaignCompletion(map, all)).toBe(100);
  });

  test("finds a node across campaigns for the wash queue", () => {
    expect(findCampaignNode(set, "railway-0")?.campaign.id).toBe("railway");
    expect(findCampaignNode(set, "nope")).toBeNull();
  });
});

describe("washing machine", () => {
  test("queues once, needs two clean cycles and resets on a dirty one", () => {
    let queue = enqueueWash([], { nodeId: "map-0", campaign: "map", label: "Norway" });
    queue = enqueueWash(queue, { nodeId: "map-0", campaign: "map", label: "Norway" });
    expect(queue).toHaveLength(1);

    queue = recordWashCycle(queue, "map-0", true);
    expect(queue[0].cycles).toBe(1);
    expect(washRemaining(queue)).toBe(1);

    queue = recordWashCycle(queue, "map-0", false);
    expect(queue[0].cycles).toBe(0);

    queue = recordWashCycle(queue, "map-0", true);
    queue = recordWashCycle(queue, "map-0", true);
    expect(queue).toHaveLength(0);
    expect(WASH_CYCLES_REQUIRED).toBe(2);
  });
});
