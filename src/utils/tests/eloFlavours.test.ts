import { describe, expect, test } from "vitest";
import type { Engine, LocalEngine } from "@/utils/engines";
import {
  clampRange,
  DEFAULT_START_RATING,
  defaultRange,
  defaultRanges,
  ELO_FLAVOURS_KEY,
  eloOpponentEngines,
  emptyEloFlavours,
  emptyEloProfile,
  expectedScore,
  FLAVOURS,
  flavourPool,
  formatDelta,
  formatExpectedScore,
  formatRangeLabel,
  formatRating,
  HISTORY_LIMIT,
  hundredBands,
  opponentBands,
  isEloFlavour,
  isValidRange,
  kFactor,
  loadEloFlavours,
  parseEloFlavours,
  parseEloRanges,
  pickTarget,
  recommendedOpponent,
  recommendedOpponentInRange,
  resetEloFlavours,
  saveEloFlavours,
  updateRating,
  type EloFlavoursStorage,
} from "@/utils/eloFlavours";

const DATE = "2026-01-01T00:00:00.000Z";

function memoryStorage(): EloFlavoursStorage {
  const items = new Map<string, string>();
  return {
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => void items.set(key, value),
    removeItem: (key) => void items.delete(key),
  };
}

describe("Elo flavours", () => {
  test("win, draw and loss move the rating the right way", () => {
    const profile = emptyEloProfile(1200);

    const win = updateRating(profile, 1200, 1, DATE);
    expect(win.rating).toBe(1220);
    expect(win.games).toBe(1);
    expect(win.history[0]).toMatchObject({ delta: 20, opponentElo: 1200, result: "win" });

    const loss = updateRating(profile, 1200, 0, DATE);
    expect(loss.rating).toBe(1180);
    expect(loss.history[0]).toMatchObject({ delta: -20, result: "loss" });

    const draw = updateRating(profile, 1200, 0.5, DATE);
    expect(draw.rating).toBe(1200);
    expect(draw.history[0]).toMatchObject({ delta: 0, result: "draw" });

    // A draw against a stronger opponent is worth points.
    expect(updateRating(profile, 1600, 0.5, DATE).rating).toBeGreaterThan(profile.rating);
  });

  test("beating a stronger opponent gains more than beating a weaker one", () => {
    const profile = emptyEloProfile(1200);
    const upset = updateRating(profile, 1600, 1, DATE).history[0].delta;
    const expectedWin = updateRating(profile, 800, 1, DATE).history[0].delta;
    expect(upset).toBeGreaterThan(expectedWin);
    expect(expectedScore(1200, 1600)).toBeLessThan(expectedScore(1200, 800));
  });

  test("K-factor follows Lucas' FIDE bands", () => {
    expect(kFactor(1200, 1500)).toBe(40);
    expect(kFactor(1201, 1500)).toBe(32);
    expect(kFactor(2100, 1500)).toBe(32);
    expect(kFactor(2101, 2399)).toBe(24);
    expect(kFactor(2101, 2400)).toBe(16);
    expect(kFactor(2800, 2400)).toBe(16);
  });

  test("peak keeps the best rating after a slide", () => {
    const afterWin = updateRating(emptyEloProfile(1200), 1200, 1, DATE);
    const afterLoss = updateRating(afterWin, 1200, 0, DATE);
    expect(afterLoss.rating).toBeLessThan(afterWin.rating);
    expect(afterLoss.peak).toBe(afterWin.rating);
  });

  test("history is capped at the newest entries", () => {
    let profile = emptyEloProfile(1200);
    for (let i = 0; i < HISTORY_LIMIT + 5; i++) {
      profile = updateRating(profile, 1200, i % 2 === 0 ? 1 : 0, DATE);
    }
    expect(profile.games).toBe(HISTORY_LIMIT + 5);
    expect(profile.history).toHaveLength(HISTORY_LIMIT);
    expect(profile.history.at(-1)?.rating).toBe(profile.rating);
  });

  test("each flavour keeps its own profile", () => {
    const state = emptyEloFlavours();
    const played = {
      ...state,
      profiles: { ...state.profiles, lichess: updateRating(state.profiles.lichess, 1500, 1, DATE) },
    };
    expect(played.profiles.lichess.rating).not.toBe(state.profiles.fide.rating);
    expect(played.profiles.fide).toEqual(state.profiles.fide);
    expect(played.profiles.fics).toEqual(state.profiles.fics);

    // Persisted data for one flavour does not overwrite the others.
    const parsed = parseEloFlavours({
      version: 1,
      profiles: { lichess: { rating: 1800, games: 12, peak: 1850, history: [] } },
    });
    expect(parsed.profiles.lichess.rating).toBe(1800);
    expect(parsed.profiles.fide.rating).toBe(flavourPool("fide").seed);
    expect(parsed.profiles.fics.games).toBe(0);
  });

  test("storage round-trips, versions and resets", () => {
    const storage = memoryStorage();
    const state = emptyEloFlavours();
    state.profiles.fide = updateRating(state.profiles.fide, 1400, 0, DATE);
    saveEloFlavours(storage, state);
    expect(storage.getItem(ELO_FLAVOURS_KEY)).toContain('"version":1');
    expect(loadEloFlavours(storage)).toEqual(state);

    expect(parseEloFlavours({ version: 0, profiles: {} })).toEqual(emptyEloFlavours());
    expect(parseEloFlavours(null)).toEqual(emptyEloFlavours());
    expect(parseEloFlavours({ version: 1, profiles: "nope" })).toEqual(emptyEloFlavours());

    storage.setItem(ELO_FLAVOURS_KEY, "not json");
    expect(loadEloFlavours(storage)).toEqual(emptyEloFlavours());

    const reset = resetEloFlavours(storage);
    expect(storage.getItem(ELO_FLAVOURS_KEY)).toBeNull();
    expect(reset).toEqual(emptyEloFlavours());
  });

  test("malformed profiles fall back without losing valid ones", () => {
    const parsed = parseEloFlavours({
      version: 1,
      profiles: {
        lichess: { rating: "high", games: -3, peak: 900, history: [{ rating: 1 }] },
        fide: { rating: 1550, games: 4, peak: 1500, history: [] },
      },
    });
    expect(parsed.profiles.lichess.rating).toBe(flavourPool("lichess").seed);
    expect(parsed.profiles.lichess.games).toBe(0);
    expect(parsed.profiles.lichess.peak).toBe(flavourPool("lichess").seed);
    expect(parsed.profiles.lichess.history).toEqual([]);
    expect(parsed.profiles.fide.rating).toBe(1550);
    expect(parsed.profiles.fide.peak).toBe(1550);
  });

  test("pool helpers and formatting stay in range", () => {
    const profile = emptyEloProfile(DEFAULT_START_RATING);
    const next = recommendedOpponent(profile, "lichess");
    const pool = flavourPool("lichess");
    expect(next).toBeGreaterThanOrEqual(pool.min);
    expect(next).toBeLessThanOrEqual(pool.max);

    expect(recommendedOpponent({ ...profile, rating: 100 }, "fide")).toBe(flavourPool("fide").min);
    expect(recommendedOpponent({ ...profile, rating: 5000 }, "fide")).toBe(flavourPool("fide").max);

    expect(formatRating(1499.6)).toBe("1500");
    expect(formatDelta(12)).toBe("+12");
    expect(formatDelta(-8)).toBe("-8");
    expect(formatDelta(0)).toBe("0");
    expect(formatExpectedScore(0.5)).toBe("50%");
    expect(formatExpectedScore(2)).toBe("100%");
    expect(isEloFlavour("lichess")).toBe(true);
    expect(isEloFlavour("fide")).toBe(true);
    expect(isEloFlavour("chesscom")).toBe(false);
    expect(isEloFlavour("unknown")).toBe(false);
  });

  test("ranges clamp to the pool and reject inverted bounds", () => {
    const pool = flavourPool("lichess");
    expect(clampRange({ min: -500, max: 9999 }, "lichess")).toEqual({
      min: pool.min,
      max: pool.max,
    });
    // Ranges are exact, so a 100-point band survives clamping.
    expect(clampRange({ min: 1002, max: 1799 }, "lichess")).toEqual({ min: 1002, max: 1799 });
    // Pools stay isolated: FIDE reaches higher than Lichess.
    expect(clampRange({ min: 3000, max: 3200 }, "fide")).toEqual({
      min: flavourPool("fide").max,
      max: flavourPool("fide").max,
    });
    expect(clampRange({ min: 3000, max: 3200 }, "lichess")).toEqual({
      min: flavourPool("lichess").max,
      max: flavourPool("lichess").max,
    });

    expect(isValidRange({ min: 1200, max: 1200 })).toBe(true);
    expect(isValidRange({ min: 1800, max: 1500 })).toBe(false);
    expect(isValidRange({ min: Number.NaN, max: 1500 })).toBe(false);
    expect(() => clampRange({ min: 1800, max: 1500 }, "lichess")).toThrow(RangeError);
    expect(() => pickTarget({ min: 1800, max: 1500 })).toThrow(RangeError);
  });

  test("targets stay inside the selected range", () => {
    const range = { min: 1500, max: 1800 };
    expect(pickTarget(range, () => 0)).toBe(1500);
    expect(pickTarget(range, () => 1)).toBe(1800);
    const middle = pickTarget(range, () => 0.5);
    expect(middle).toBeGreaterThanOrEqual(range.min);
    expect(middle).toBeLessThanOrEqual(range.max);

    expect(recommendedOpponentInRange(emptyEloProfile(1200), "lichess", range)).toBe(1500);
    expect(recommendedOpponentInRange(emptyEloProfile(2500), "lichess", range)).toBe(1800);
    expect(recommendedOpponentInRange(emptyEloProfile(1650), "lichess", range)).toBe(1650);
  });

  test("100-point bands tile each pool like Lucas levels", () => {
    const bands = hundredBands("lichess");
    expect(bands[0]).toEqual({ min: 800, max: 899 });
    expect(bands.some((band) => band.min === 1500 && band.max === 1599)).toBe(true);
    for (const band of bands) {
      expect(band.max - band.min).toBe(99);
      expect(band.min).toBeGreaterThanOrEqual(flavourPool("lichess").min);
      expect(band.max).toBeLessThanOrEqual(flavourPool("lichess").max);
    }
    expect(hundredBands("fics").some((band) => band.min === 1200 && band.max === 1299)).toBe(true);
  });

  test("opponent bands stay within 400 points of your Elo, like Lucas", () => {
    const bands = opponentBands("fide", 1600);
    expect(bands[0]).toEqual({ min: 1200, max: 1299 });
    expect(bands.at(-1)).toEqual({ min: 1900, max: 1999 });
    expect(bands.some((band) => band.min === 1700)).toBe(true);

    // Below the platform minimum: only the first playable band.
    expect(opponentBands("fide", 500)).toEqual([{ min: 1000, max: 1099 }]);
    // Above the platform maximum: the top bands up to level 28.
    expect(opponentBands("fide", 2890).at(-1)).toEqual({ min: 2800, max: 2899 });
  });

  test("each flavour keeps its own range", () => {    const ranges = defaultRanges();
    expect(Object.keys(ranges).sort()).toEqual(
      FLAVOURS.map((flavour) => flavour.id).sort(),
    );
    const edited = { ...ranges, fide: { min: 2000, max: 2200 } };
    expect(edited.lichess).toEqual(ranges.lichess);
    expect(formatRangeLabel(edited.fide, "fide")).toBe("2000-2200 (FIDE)");
    expect(formatRangeLabel(ranges.lichess, "lichess")).toBe("1400-1800 (Lichess)");

    const parsed = parseEloRanges({
      fide: { min: 2000, max: 2200 },
      lichess: { min: 1900, max: 1700 },
      fics: { min: "high", max: 1500 },
    });
    expect(parsed.fide).toEqual({ min: 2000, max: 2200 });
    expect(parsed.lichess).toEqual(defaultRange("lichess"));
    expect(parsed.fics).toEqual(defaultRange("fics"));
    expect(parseEloRanges(null)).toEqual(defaultRanges());
  });
});

describe("Elo opponent availability", () => {
  const localEngine = (overrides: Partial<LocalEngine> = {}): LocalEngine => ({
    type: "local",
    id: "engine-1",
    name: "Stockfish",
    version: "17",
    path: "/engines/stockfish",
    ...overrides,
  });

  const remoteEngine = (type: "lichess" | "chessdb"): Engine => ({
    type,
    id: `remote-${type}`,
    name: type === "lichess" ? "Lichess Cloud" : "ChessDB",
    url: "https://example.com",
  });

  test("no engines means no Elo opponent", () => {
    expect(eloOpponentEngines([])).toEqual([]);
  });

  test("remote engines are never Elo opponents", () => {
    expect(eloOpponentEngines([remoteEngine("lichess"), remoteEngine("chessdb")])).toEqual([]);
  });

  test("a local engine is available", () => {
    const engine = localEngine({ loaded: true });
    expect(eloOpponentEngines([engine])).toEqual([engine]);
  });

  test("engines that cannot play the variant are filtered out", () => {
    const normal = localEngine({ id: "normal" });
    const fairy = localEngine({
      id: "fairy",
      settings: [{ name: "UCI_Variant", value: "true" }],
    });

    expect(eloOpponentEngines([normal], "antichess")).toEqual([]);
    expect(eloOpponentEngines([normal, fairy], "antichess").map((e) => e.id)).toEqual(["fairy"]);
    // Standard chess works with any local engine.
    expect(eloOpponentEngines([normal], "standard").map((e) => e.id)).toEqual(["normal"]);
  });

  test("loaded engines come first and the rest keep their order", () => {
    const idleA = localEngine({ id: "a", loaded: false });
    const loaded = localEngine({ id: "b", loaded: true });
    const idleC = localEngine({ id: "c" });

    expect(eloOpponentEngines([idleA, loaded, idleC]).map((e) => e.id)).toEqual(["b", "a", "c"]);
    expect(eloOpponentEngines([idleA, loaded])[0]).toBe(loaded);
  });
});
