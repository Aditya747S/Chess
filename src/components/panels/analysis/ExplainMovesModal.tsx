import { NumberInput, Portal, ScrollArea, Select } from "@mantine/core";
import { IconInfoCircle } from "@tabler/icons-react";
import { atom, useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  events,
  type BestMoves,
  type BestMovesPayload,
  type EngineOption,
  type EngineOptions,
  type GoMode,
  type ScoreValue,
} from "@/bindings";
import {
  activeTabAtom,
  engineMovesFamily,
  engineProgressFamily,
  enginesAtom,
  playingEngineIdsAtom,
  tabEngineSettingsFamily,
} from "@/state/atoms";
import {
  coachShapeOverrideAtom,
  explainEngineOwnerAtom,
  explainMovesEngineIdAtom,
  explainMovesOpenAtom,
} from "@/state/workbench";
import { positionSetupActiveAtom } from "@/state/positionSetup";
import { positionFromFen } from "@/utils/chessops";
import {
  classifyMoveQuality,
  describeMove,
  listAllLegalMoves,
  type MoveQuality,
} from "@/utils/coach";
import { getEngineConfigCached } from "@/utils/engineCapabilities";
import { getBestMoves, killEngine, type LocalEngine } from "@/utils/engines";
import { formatScore } from "@/utils/score";
import { rulesFromVariant } from "@/utils/variants";
import classes from "./ExplainMovesModal.module.css";

interface DisplayMoveRow {
  uci: string;
  san: string;
  from: string;
  to: string;
  quality: MoveQuality;
  scoreText: string;
  depth: number;
  pv: string;
  reason: string;
  tags: string[];
}

interface RestoreEntry {
  engine: LocalEngine;
  tab: string;
  fen: string;
  moves: string[];
  go: GoMode;
  restoreOptions: EngineOption[];
  /** Whether the engine was searching before Explain Moves took it over. */
  playing: boolean;
}

const QUALITY_META: Record<
  MoveQuality,
  { labelKey: string; dotClass: string; scoreClass: string }
> = {
  best: {
    labelKey: "ExplainMoves.Quality.Best",
    dotClass: classes.dotBest,
    scoreClass: classes.scoreBest,
  },
  sacrifice: {
    labelKey: "ExplainMoves.Quality.Sacrifice",
    dotClass: classes.dotSacrifice,
    scoreClass: classes.scoreSacrifice,
  },
  good: {
    labelKey: "ExplainMoves.Quality.Good",
    dotClass: classes.dotGood,
    scoreClass: classes.scoreGood,
  },
  inaccuracy: {
    labelKey: "ExplainMoves.Quality.Inaccuracy",
    dotClass: classes.dotInaccuracy,
    scoreClass: classes.scoreInaccuracy,
  },
  mistake: {
    labelKey: "ExplainMoves.Quality.Mistake",
    dotClass: classes.dotMistake,
    scoreClass: classes.scoreMistake,
  },
  blunder: {
    labelKey: "ExplainMoves.Quality.Blunder",
    dotClass: classes.dotBlunder,
    scoreClass: classes.scoreBlunder,
  },
};

const GROUP_ORDER: MoveQuality[] = [
  "best",
  "sacrifice",
  "good",
  "inaccuracy",
  "mistake",
  "blunder",
];

const EMPTY_MOVES: string[] = [];
/** Sentinel so the "none" choice is an explicit option in the move Select. */
const EXPLAIN_NONE = "__none__";
const EXPLAIN_GO_MODE: GoMode = { t: "Time", c: 2000 };
const EXPLAIN_SEARCH_TIMEOUT_MS = 8000;

interface PinnedResult {
  move: string;
  score: ScoreValue | null;
  best: ScoreValue | null;
  pv: string;
  reason: string;
  tags: string[];
  quality: MoveQuality | null;
  pending: boolean;
}

type EngineSetting = { name: string; value: string | number | boolean | null };

function explainOptionsFor(
  settings: EngineSetting[] | null | undefined,
  variant: string | null | undefined,
  maxPv: number,
): EngineOption[] {
  const baseOptions: EngineOption[] = (settings ?? [])
    .filter((s) => s.name.toLowerCase() !== "uci_variant")
    .map((s) => ({ name: s.name, value: s.value?.toString() ?? "" }));
  const rules = rulesFromVariant(variant);
  const variantOptions: EngineOption[] =
    rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }];
  return [
    ...baseOptions.filter(
      (o) => !["multipv", "threads", "hash"].includes(o.name.toLowerCase()),
    ),
    ...variantOptions,
    // Explanations are short: one core and a small table are plenty.
    { name: "Threads", value: "1" },
    { name: "Hash", value: "64" },
    { name: "MultiPV", value: String(maxPv) },
  ];
}

/**
 * `get_best_moves` triggers a search and returns before it finishes; finished
 * lines arrive as `bestMovesPayload` events. Wait for the matching payload.
 */
function searchForLines(
  engine: LocalEngine,
  tab: string,
  options: EngineOptions,
  signal?: AbortSignal,
): Promise<BestMoves[] | null> {
  if (signal?.aborted) return Promise.resolve(null);
  const matches = (payload: BestMovesPayload) =>
    payload.engine === engine.id &&
    payload.tab === tab &&
    payload.fen === options.fen &&
    payload.moves.length === options.moves.length &&
    payload.moves.every((move, index) => move === options.moves[index]);

  return new Promise((resolve) => {
    let settled = false;
    let latest: BestMoves[] | null = null;
    let unlisten: (() => void) | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const finish = (lines: BestMoves[] | null) => {
      if (settled) return;
      settled = true;
      if (timer) clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
      unlisten?.();
      resolve(lines);
    };
    const onAbort = () => finish(null);
    signal?.addEventListener("abort", onAbort, { once: true });
    timer = setTimeout(() => finish(latest), EXPLAIN_SEARCH_TIMEOUT_MS);

    void (async () => {
      try {
        const stop = await events.bestMovesPayload.listen(({ payload }) => {
          if (!matches(payload)) return;
          if (payload.bestLines.length > 0) latest = payload.bestLines;
          if (payload.progress >= 100) {
            finish(payload.bestLines.length > 0 ? payload.bestLines : latest);
          }
        });
        if (settled) {
          stop();
          return;
        }
        unlisten = stop;
        const immediate = await getBestMoves(engine, tab, EXPLAIN_GO_MODE, options);
        if (immediate && immediate[1].length > 0) finish(immediate[1]);
      } catch {
        finish(latest);
      }
    })();
  });
}

function groupRows(
  rows: DisplayMoveRow[],
  filterQuality: MoveQuality | "all",
): { quality: MoveQuality; items: DisplayMoveRow[] }[] {
  const map = new Map<MoveQuality, DisplayMoveRow[]>();
  for (const q of GROUP_ORDER) map.set(q, []);
  for (const row of rows) {
    map.get(row.quality)?.push(row);
  }
  return GROUP_ORDER.filter(
    (q) => (map.get(q)?.length ?? 0) > 0 && (filterQuality === "all" || filterQuality === q),
  ).map((q) => ({
    quality: q,
    items: map.get(q)!,
  }));
}

/**
 * Explains the lines the selected local engine is producing. While open it
 * drives that process with MultiPV at the legal-move maximum and restores it
 * on close: a game search it interrupted is restarted, an idle process is killed.
 */
export function ExplainMovesModal({
  fen,
  engineKey,
  variant,
  searchFen,
  searchMoves,
}: {
  fen: string;
  engineKey?: string;
  variant?: string | null;
  searchFen?: string;
  searchMoves?: string[];
}) {
  const { t } = useTranslation();
  const opened = useAtomValue(explainMovesOpenAtom);
  const openedRef = useRef(opened);
  openedRef.current = opened;
  const positionSetupActive = useAtomValue(positionSetupActiveAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);
  const playingIds = useAtomValue(playingEngineIdsAtom);
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  const setExplainOwner = useSetAtom(explainEngineOwnerAtom);
  const [storedEngineId, setStoredEngineId] = useAtom(explainMovesEngineIdAtom);

  // Every loaded or playing local process is an active engine, including the
  // opponent engine in a game and any other engine started from the engines panel.
  const activeEngines = useMemo(
    () =>
      (engines ?? []).filter(
        (e): e is LocalEngine => e.type === "local" && (Boolean(e.loaded) || playingIds.has(e.id)),
      ),
    [engines, playingIds],
  );

  // A stored engine that is no longer active falls back to the first one.
  const selectedEngine = useMemo(
    () => activeEngines.find((engine) => engine.id === storedEngineId) ?? activeEngines[0] ?? null,
    [activeEngines, storedEngineId],
  );
  const selectedEngineId = selectedEngine?.id ?? "";

  const engineSettings = useAtomValue(
    useMemo(
      () =>
        atom((get) =>
          get(
            tabEngineSettingsFamily({
              tab: activeTab ?? "",
              engineId: selectedEngineId,
              defaultSettings: selectedEngine?.settings ?? undefined,
              defaultGo: selectedEngine?.go ?? undefined,
              defaultEnabled: false,
            }),
          ),
        ),
      [activeTab, selectedEngineId, selectedEngine?.settings, selectedEngine?.go],
    ),
  );

  const engineMoves = useAtomValue(
    useMemo(
      () =>
        atom((get) => get(engineMovesFamily({ tab: activeTab ?? "", engine: selectedEngineId }))),
      [activeTab, selectedEngineId],
    ),
  );
  const engineProgress = useAtomValue(
    useMemo(
      () =>
        atom((get) =>
          get(engineProgressFamily({ tab: activeTab ?? "", engine: selectedEngineId })),
        ),
      [activeTab, selectedEngineId],
    ),
  );

  // The engine search position matches the tree search the listener stores
  // payloads under; fall back to the current position for direct callers.
  const searchMovesKey = (searchMoves ?? EMPTY_MOVES).join(",");
  const resolvedSearchMoves = useMemo(
    () => (searchMovesKey ? searchMovesKey.split(",") : EMPTY_MOVES),
    [searchMovesKey],
  );
  const searchFenValue = searchFen ?? fen;

  const [hoveredUci, setHoveredUci] = useState<string | null>(null);
  const [filterQuality, setFilterQuality] = useState<MoveQuality | "all">("all");
  const [explainLimit, setExplainLimit] = useState(() => {
    const stored = Number(localStorage.getItem("explain-moves-limit"));
    return Number.isFinite(stored) && stored >= 1 ? Math.min(64, stored) : 20;
  });
  const [pinnedUci, setPinnedUci] = useState<string | null>(null);
  const [pinnedResult, setPinnedResult] = useState<PinnedResult | null>(null);
  const pinnedSeqRef = useRef(0);
  const updateExplainLimit = (value: number) => {
    const next = Math.max(1, Math.min(64, Math.round(value) || 20));
    setExplainLimit(next);
    localStorage.setItem("explain-moves-limit", String(next));
  };

  useEffect(() => {
    pinnedSeqRef.current++;
    setPinnedUci(null);
    setPinnedResult(null);
    setFilterQuality("all");
    setCoachShapes([]);
    setHoveredUci(null);
  }, [opened, fen, variant, setCoachShapes]);

  const [pos] = useMemo(() => positionFromFen(fen, variant), [fen, variant]);

  // Describing every legal move is expensive; the engine sends many line
  // updates per second, so compute it once per position.
  const descriptors = useMemo(
    () => (pos ? listAllLegalMoves(pos, variant).map((lm) => describeMove(pos, lm)) : []),
    [pos, variant],
  );
  const descriptorByUci = useMemo(
    () => new Map(descriptors.map((desc) => [desc.uci, desc])),
    [descriptors],
  );

  const legalMoveCount = Math.max(1, descriptors.length);

  const overrideRef = useRef<Map<string, RestoreEntry>>(new Map());
  // One engine request at a time: rapid FEN changes must not interleave
  // setoption/go commands, or MultiPV ends up on the wrong value.
  const requestSeqRef = useRef(0);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  // Latest explain search options, so a pinned analysis can restore the live
  // MultiPV search after its reply search finishes.
  const mainExplainRef = useRef<{ tab: string; engineId: string; options: EngineOption[] } | null>(null);
  const liveBestScoreRef = useRef<ScoreValue | null>(null);
  // Latest game ownership, so a queued restore never restarts an engine the
  // game has already released.
  const playingIdsRef = useRef(playingIds);
  playingIdsRef.current = playingIds;
  // Unmount and tab teardown invalidate queued explain work.
  const aliveRef = useRef(true);
  const teardownGenerationRef = useRef(0);
  const enqueueEngineRequest = useCallback((job: () => Promise<void>) => {
    queueRef.current = queueRef.current.then(job, job);
  }, []);

  useEffect(() => {
    return () => {
      aliveRef.current = false;
    };
  }, []);

  // Hand an engine back exactly as it was. A game search that Explain Moves
  // interrupted is restarted with its old go mode and options only while the
  // game still owns that engine; otherwise the process is released.
  const restoreEntry = useCallback(async (entry: RestoreEntry) => {
    if (entry.playing && playingIdsRef.current.has(entry.engine.id)) {
      await commands.stopEngine(entry.engine.id, entry.tab).catch(() => {});
      await getBestMoves(entry.engine, entry.tab, entry.go, {
        fen: entry.fen,
        moves: entry.moves,
        extraOptions: entry.restoreOptions,
      }).catch(() => {});
      return;
    }
    // shortcut: an idle (or no longer playing) engine has no search to restore,
    // so its process is killed instead of applying options through a dummy search.
    await killEngine(entry.engine, entry.tab).catch(() => {});
  }, []);

  const restoreEngine = useCallback(() => {
    // Invalidate every queued job before touching the engine.
    requestSeqRef.current++;
    const generation = ++teardownGenerationRef.current;
    const previous = overrideRef.current;
    overrideRef.current = new Map();
    setExplainOwner(null);
    for (const entry of previous.values()) {
      void commands.stopEngine(entry.engine.id, entry.tab).catch(() => {});
    }
    if (previous.size === 0) return;
    enqueueEngineRequest(async () => {
      for (const entry of previous.values()) {
        if (generation !== teardownGenerationRef.current) return;
        await restoreEntry(entry);
      }
    });
  }, [enqueueEngineRequest, restoreEntry, setExplainOwner]);

  // Changing the selected engine or the tab releases the previous process
  // immediately (its search is stopped at once, the process is killed or handed
  // back in the queue) instead of leaving it running until the new search finishes.
  const previousExplainKey = useRef<string | null>(null);
  useEffect(() => {
    const key = activeTab ? `${activeTab}:${selectedEngineId}` : null;
    const previous = previousExplainKey.current;
    previousExplainKey.current = key;
    if (!opened || positionSetupActive) return;
    if (!previous || previous === key) return;
    restoreEngine();
  }, [activeTab, selectedEngineId, opened, positionSetupActive, restoreEngine]);

  // A tab teardown unmounts the board's engine listeners: drop queued work for
  // the old tab before anything can restart it.
  useEffect(() => {
    return () => {
      requestSeqRef.current++;
      teardownGenerationRef.current++;
    };
  }, [activeTab]);

  useEffect(() => {
    if (!opened || positionSetupActive) return;
    const tab = activeTab;
    const engine = selectedEngine;
    if (!tab || !engine) {
      restoreEngine();
      return;
    }

    const seq = ++requestSeqRef.current;
    // A stale job must never restart an engine after the panel closed, its tab
    // was torn down, or the modal unmounted.
    const isCurrent = () => seq === requestSeqRef.current && openedRef.current && aliveRef.current;
    const settings = engineSettings;
    const wasPlaying = playingIds.has(engine.id);

    void (async () => {
      const config = await getEngineConfigCached(engine.path).catch(() => null);
      if (!isCurrent()) return;

      const baseOptions: EngineOption[] = (settings.settings ?? [])
        .filter((s) => s.name.toLowerCase() !== "uci_variant")
        .map((s) => ({ name: s.name, value: s.value?.toString() ?? "" }));
      const rules = rulesFromVariant(variant);
      const variantOptions: EngineOption[] =
        rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }];
      // Always put MultiPV back explicitly, even when the tab never set one.
      const tabMultiPv = baseOptions.find((o) => o.name.toLowerCase() === "multipv")?.value ?? "1";
      const restoreOptions: EngineOption[] = [
        ...baseOptions.filter((o) => o.name.toLowerCase() !== "multipv"),
        ...variantOptions,
        { name: "MultiPV", value: tabMultiPv },
      ];

      let engineMax = legalMoveCount;
      const multipvOption = config?.options.find(
        (o) => o.type === "spin" && o.value.name.toLowerCase() === "multipv",
      );
      if (multipvOption?.type === "spin" && multipvOption.value.max !== null) {
        engineMax = Number(multipvOption.value.max);
      }
      // The reader only completes a set when all requested lines arrive, so
      // never ask for more than the engine can produce.
      const maxPv = Math.max(1, Math.min(engineMax, legalMoveCount, explainLimit));
      const explainOptions = explainOptionsFor(settings.settings, variant, maxPv);
      mainExplainRef.current = { tab, engineId: engine.id, options: explainOptions };

      const entry: RestoreEntry = {
        engine,
        tab,
        fen: searchFenValue,
        moves: resolvedSearchMoves,
        go: settings.go ?? ({ t: "Infinite" } as GoMode),
        restoreOptions,
        playing: wasPlaying,
      };

      enqueueEngineRequest(async () => {
        if (!isCurrent()) return;
        setExplainOwner({ tab, engines: [engine.id] });
        for (const [id, previous] of overrideRef.current) {
          if (!isCurrent()) return;
          if (id !== engine.id) {
            await restoreEntry(previous);
          }
        }
        if (!isCurrent()) return;
        overrideRef.current = new Map([[engine.id, entry]]);

        await getBestMoves(engine, tab, EXPLAIN_GO_MODE, {
          fen: searchFenValue,
          moves: resolvedSearchMoves,
          extraOptions: explainOptions,
        }).catch(() => {});
      });
    })();
  }, [
    opened,
    positionSetupActive,
    fen,
    searchFenValue,
    resolvedSearchMoves,
    selectedEngine,
    engineSettings,
    playingIds,
    activeTab,
    variant,
    legalMoveCount,
    explainLimit,
    enqueueEngineRequest,
    restoreEngine,
    setExplainOwner,
    restoreEntry,
  ]);

  useEffect(() => {
    if (opened || positionSetupActive) return;
    restoreEngine();
  }, [opened, positionSetupActive, restoreEngine]);

  useEffect(() => () => restoreEngine(), [restoreEngine]);

  const linesKey = engineKey ?? `${searchFenValue}:${resolvedSearchMoves.join(",")}`;
  liveBestScoreRef.current =
    engineMoves.get(linesKey)?.[0]?.score.value ??
    engineMoves.get(`${fen}:`)?.[0]?.score.value ??
    null;

  const rows = useMemo<DisplayMoveRow[]>(() => {
    if (!pos) return [];
    const turn = pos.turn;
    // Engine scores are White-POV; show them from the side to move.
    const pov = turn === "black" ? -1 : 1;
    const toPov = (score: ScoreValue): ScoreValue =>
      pov === 1 ? score : { type: score.type, value: -score.value };

    const liveLines: BestMoves[] = engineMoves.get(linesKey) ?? engineMoves.get(`${fen}:`) ?? [];
    if (liveLines.length === 0) return [];
    const bestScore = liveLines[0].score.value;
    return liveLines.map((line) => {
      const uci = line.uciMoves[0] ?? "";
      const desc = descriptorByUci.get(uci) ?? null;
      const quality = classifyMoveQuality(line.score.value, bestScore, turn, desc ?? undefined);
      return {
        uci,
        san: line.sanMoves[0] ?? desc?.san ?? uci,
        from: desc?.from ?? uci.slice(0, 2),
        to: desc?.to ?? uci.slice(2, 4),
        quality,
        scoreText: formatScore(toPov(line.score.value)),
        depth: line.depth,
        pv: line.sanMoves.slice(0, 5).join(" "),
        reason: desc?.reason ?? t("ExplainMoves.EngineCandidate"),
        tags: desc?.tags ?? [],
      };
    });
  }, [pos, engineMoves, linesKey, fen, descriptorByUci, t]);

  // Explain the move chosen in the dropdown by searching the position after it.
  // The queue is shared with the live explain search, and after the reply
  // search finishes the live MultiPV search is restarted.
  useEffect(() => {
    if (!opened || positionSetupActive || !pinnedUci) {
      setPinnedResult(null);
      return;
    }
    const engine = selectedEngine;
    const tab = activeTab;
    if (!engine || !tab || !pos) return;

    const descriptor = descriptorByUci.get(pinnedUci) ?? null;
    const seq = ++pinnedSeqRef.current;
    const controller = new AbortController();
    const isCurrent = () => seq === pinnedSeqRef.current && openedRef.current && aliveRef.current;
    setPinnedResult({
      move: descriptor?.san ?? pinnedUci,
      score: null,
      best: null,
      pv: "",
      reason: descriptor?.reason ?? "",
      tags: descriptor?.tags ?? [],
      quality: null,
      pending: true,
    });

    const replyOptions = explainOptionsFor(engineSettings.settings, variant, 1);
    const replyFen = searchFenValue;
    const replyMoves = [...resolvedSearchMoves, pinnedUci];
    const moveTurn = pos.turn;

    enqueueEngineRequest(async () => {
      if (!isCurrent()) return;
      const reply = await searchForLines(
        engine,
        tab,
        { fen: replyFen, moves: replyMoves, extraOptions: replyOptions },
        controller.signal,
      );
      if (!isCurrent()) return;

      const rawScore = reply?.[0]?.score.value ?? null;
      const rawBest = liveBestScoreRef.current;
      const toMoverPov = (score: ScoreValue): ScoreValue =>
        moveTurn === "black" ? { type: score.type, value: -score.value } : score;
      const quality =
        rawScore && rawBest
          ? classifyMoveQuality(rawScore, rawBest, moveTurn, descriptor ?? undefined)
          : null;

      setPinnedResult({
        move: descriptor?.san ?? pinnedUci,
        score: rawScore ? toMoverPov(rawScore) : null,
        best: rawBest ? toMoverPov(rawBest) : null,
        pv: reply?.[0]?.sanMoves.join(" ") ?? "",
        reason: descriptor?.reason ?? "",
        tags: descriptor?.tags ?? [],
        quality,
        pending: false,
      });

      const mainExplain = mainExplainRef.current;
      if (mainExplain && mainExplain.tab === tab && mainExplain.engineId === engine.id) {
        await getBestMoves(engine, tab, EXPLAIN_GO_MODE, {
          fen: searchFenValue,
          moves: resolvedSearchMoves,
          extraOptions: mainExplain.options,
        }).catch(() => {});
      }
    });

    return () => {
      controller.abort();
      if (pinnedSeqRef.current === seq) pinnedSeqRef.current++;
    };
  }, [
    opened,
    positionSetupActive,
    pinnedUci,
    selectedEngine,
    activeTab,
    pos,
    descriptorByUci,
    engineSettings.settings,
    variant,
    searchFenValue,
    resolvedSearchMoves,
    enqueueEngineRequest,
  ]);

  const hasEngineData = rows.length > 0;
  const grouped = useMemo(() => groupRows(rows, filterQuality), [rows, filterQuality]);

  const positionalFallbackRows: DisplayMoveRow[] = useMemo(() => {
    if (!pos || rows.length > 0) return [];
    return descriptors.slice(0, 24).map((desc) => {
      const from = desc.uci.slice(0, 2);
      const to = desc.uci.slice(2, 4);
      const quality: MoveQuality = desc.tags.includes("checkmate")
        ? "best"
        : desc.tags.includes("hanging")
          ? "blunder"
          : desc.tags.includes("fork") ||
              desc.tags.includes("check") ||
              desc.tags.includes("capture") ||
              desc.tags.includes("castle")
            ? "good"
            : "good";
      return {
        uci: desc.uci,
        san: desc.san,
        from,
        to,
        quality,
        scoreText: "—",
        depth: 0,
        pv: "",
        reason: desc.reason,
        tags: desc.tags,
      };
    });
  }, [pos, rows.length, descriptors]);

  const fallbackGrouped = useMemo(
    () => groupRows(positionalFallbackRows, filterQuality),
    [positionalFallbackRows, filterQuality],
  );

  const previewArrow = (row: DisplayMoveRow | null) => {
    if (!row || !row.from || !row.to) {
      setCoachShapes([]);
      setHoveredUci(null);
      return;
    }
    setHoveredUci(row.uci);
    setCoachShapes([
      {
        orig: row.from as any,
        dest: row.to as any,
        brush:
          row.quality === "blunder"
            ? "red"
            : row.quality === "mistake" || row.quality === "inaccuracy"
              ? "yellow"
              : "green",
      },
    ]);
  };

  const renderGroups = (groups: { quality: MoveQuality; items: DisplayMoveRow[] }[]) =>
    groups.map(({ quality, items }) => {
      const meta = QUALITY_META[quality];
      return (
        <section key={quality} className={classes.group}>
          <div className={classes.groupHeader}>
            <span className={classes.groupLabelWrap}>
              <span className={`${classes.qualityDot} ${meta.dotClass}`} aria-hidden="true" />
              <span className={classes.groupLabel}>{t(meta.labelKey)}</span>
            </span>
            <span className={classes.groupCount}>{items.length}</span>
          </div>
          {items.map((row) => {
            const isActive = hoveredUci === row.uci;
            return (
              <button
                key={row.uci}
                type="button"
                data-quality={quality}
                className={`${classes.moveRow} ${isActive ? classes.moveRowActive : ""}`}
                onMouseEnter={() => previewArrow(row)}
                onMouseLeave={() => previewArrow(null)}
                onFocus={() => previewArrow(row)}
                onBlur={() => previewArrow(null)}
                onClick={() => previewArrow(row)}
              >
                <div className={classes.rowTop}>
                  <span className={classes.moveSanWrap}>
                    <span className={`${classes.qualityDot} ${meta.dotClass}`} aria-hidden="true" />
                    <span className={classes.moveSan}>{row.san}</span>
                  </span>
                  <span className={classes.scoreMeta}>
                    <span className={`${classes.scoreValue} ${meta.scoreClass}`}>
                      {row.scoreText}
                    </span>
                    {row.depth > 0 && <span className={classes.depthLabel}>d{row.depth}</span>}
                  </span>
                </div>

                <div className={classes.reason}>{row.reason}</div>

                {row.tags.length > 0 && (
                  <div className={classes.metaRow}>
                    {row.tags.map((tag) => (
                      <span
                        key={tag}
                        className={`${classes.tag} ${
                          tag === "hanging"
                            ? classes.tagDanger
                            : tag === "checkmate" || tag === "fork"
                              ? classes.tagPositive
                              : ""
                        }`}
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                )}

                {row.pv && (
                  <div className={classes.pvLine}>
                    <span className={classes.pvPrefix}>PV</span>
                    {row.pv}
                  </div>
                )}
              </button>
            );
          })}
        </section>
      );
    });

  const engineRunning = engineProgress < 100;
  const sideToMove = pos?.turn === "black" ? "Black" : "White";
  const statusText = !selectedEngine
    ? t("ExplainMoves.NoEngine")
    : !engineRunning
      ? t("ExplainMoves.EngineStopped")
      : hasEngineData
        ? t("ExplainMoves.LiveLines")
        : t("ExplainMoves.WaitingFor", { engine: selectedEngine.name });

  const engineOptions = activeEngines.map((engine) => ({
    value: engine.id,
    label: engine.name,
  }));
  const explainMoveOptions = [
    { value: EXPLAIN_NONE, label: t("ExplainMoves.None") },
    ...descriptors.map((desc) => ({ value: desc.uci, label: desc.san })),
  ];

  if (!opened || positionSetupActive) return null;

  return (
    <Portal target="#explainMoves">
      <aside aria-label={t("ExplainMoves.Title")} className={classes.panel}>
        <div className={classes.header}>
          <div className={classes.turnIndicator}>
            <span
              className={`${classes.turnSwatch} ${
                sideToMove === "White" ? classes.turnSwatchWhite : classes.turnSwatchBlack
              }`}
              aria-hidden="true"
            />
            <span className={classes.turnLabel}>
              {t(sideToMove === "White" ? "Fen.WhiteToMove" : "Fen.BlackToMove")}
            </span>
          </div>
          <span className={classes.metaText}>{statusText}</span>
        </div>

        <div className={classes.toolbar}>
          <div className={classes.control}>
            <span className={classes.controlLabel}>{t("ExplainMoves.Engine")}</span>
            <Select
              aria-label={t("ExplainMoves.Engine")}
              className={classes.engineSelect}
              size="xs"
              data={engineOptions}
              value={selectedEngineId || null}
              onChange={(value) => setStoredEngineId(value)}
              placeholder={t("ExplainMoves.NoEngine")}
              allowDeselect={false}
              disabled={activeEngines.length === 0}
            />
          </div>

          <div className={classes.control}>
            <span className={classes.controlLabel}>{t("ExplainMoves.MaxLines")}</span>
            <NumberInput
              aria-label={t("ExplainMoves.MaxLines")}
              className={classes.linesInput}
              size="xs"
              min={1}
              max={64}
              value={explainLimit}
              onChange={(value) => updateExplainLimit(Number(value))}
              clampBehavior="strict"
            />
          </div>

          <div className={`${classes.control} ${classes.controlGrow}`}>
            <span className={classes.controlLabel}>{t("ExplainMoves.ExplainMove")}</span>
            <Select
              aria-label={t("ExplainMoves.ExplainMove")}
              size="xs"
              data={explainMoveOptions}
              value={pinnedUci ?? EXPLAIN_NONE}
              onChange={(value) => setPinnedUci(!value || value === EXPLAIN_NONE ? null : value)}
              allowDeselect={false}
              searchable
            />
          </div>
        </div>

        {pinnedResult && (
          <div className={classes.pinnedResult}>
            {pinnedResult.quality && (
              <span
                className={`${classes.qualityDot} ${QUALITY_META[pinnedResult.quality].dotClass}`}
                aria-hidden="true"
              />
            )}
            <span className={classes.pinnedMove}>{pinnedResult.move}</span>
            {pinnedResult.pending ? (
              <span className={classes.pinnedMeta}>…</span>
            ) : (
              <>
                <span className={classes.pinnedScore}>
                  {pinnedResult.score ? formatScore(pinnedResult.score) : "—"}
                </span>
                {pinnedResult.quality && (
                  <span className={classes.pinnedMeta}>
                    {t(QUALITY_META[pinnedResult.quality].labelKey)}
                  </span>
                )}
                {pinnedResult.best && (
                  <span className={classes.pinnedMeta}>
                    {t("ExplainMoves.BestIs")} {formatScore(pinnedResult.best)}
                  </span>
                )}
              </>
            )}
            {pinnedResult.reason && (
              <span className={classes.pinnedReason}>{pinnedResult.reason}</span>
            )}
            {pinnedResult.tags.length > 0 && (
              <span className={classes.pinnedTags}>
                {pinnedResult.tags.map((tag) => (
                  <span
                    key={tag}
                    className={`${classes.tag} ${
                      tag === "hanging"
                        ? classes.tagDanger
                        : tag === "checkmate" || tag === "fork"
                          ? classes.tagPositive
                          : ""
                    }`}
                  >
                    {tag}
                  </span>
                ))}
              </span>
            )}
            {pinnedResult.pv && <span className={classes.pinnedPv}>{pinnedResult.pv}</span>}
          </div>
        )}

        {hasEngineData && (
          <div
            className={classes.filterBar}
            role="group"
            aria-label={t("ExplainMoves.FilterByQuality")}
          >
            <button
              type="button"
              aria-pressed={filterQuality === "all"}
              className={`${classes.filterChip} ${
                filterQuality === "all" ? classes.filterChipActive : ""
              }`}
              onClick={() => setFilterQuality("all")}
            >
              <span>{t("ExplainMoves.All")}</span>
              <span className={classes.filterCount}>{rows.length}</span>
            </button>
            {GROUP_ORDER.filter((q) => rows.some((r) => r.quality === q)).map((q) => {
              const count = rows.filter((r) => r.quality === q).length;
              const isActive = filterQuality === q;
              return (
                <button
                  key={q}
                  type="button"
                  data-quality={q}
                  aria-pressed={isActive}
                  className={`${classes.filterChip} ${isActive ? classes.filterChipActive : ""}`}
                  onClick={() => setFilterQuality(q)}
                >
                  <span
                    className={`${classes.qualityDot} ${QUALITY_META[q].dotClass}`}
                    aria-hidden="true"
                  />
                  <span>{t(QUALITY_META[q].labelKey)}</span>
                  <span className={classes.filterCount}>{count}</span>
                </button>
              );
            })}
          </div>
        )}

        <ScrollArea className={classes.scrollArea} offsetScrollbars scrollbarSize={6}>
          {!hasEngineData && (
            <div className={classes.notice}>
              <IconInfoCircle size={15} className={classes.noticeIcon} />
              <div>{t("ExplainMoves.FallbackNotice")}</div>
            </div>
          )}

          {!hasEngineData && positionalFallbackRows.length === 0 && (
            <div className={classes.emptyState}>{t("ExplainMoves.NoCandidates")}</div>
          )}

          {!hasEngineData && renderGroups(fallbackGrouped)}

          {hasEngineData && selectedEngine && (
            <section className={classes.engineSection}>
              <div className={classes.engineHeader}>
                <span className={classes.engineName}>{selectedEngine.name}</span>
                <span className={classes.engineStatus}>
                  {engineRunning ? t("ExplainMoves.LiveLines") : t("ExplainMoves.EngineStopped")}
                </span>
              </div>
              {renderGroups(grouped)}
            </section>
          )}
        </ScrollArea>

        <div className={classes.footer}>
          <span className={classes.footerHint}>
            {engineRunning ? t("ExplainMoves.FooterHint") : t("ExplainMoves.FooterStopped")}
          </span>
        </div>
      </aside>
    </Portal>
  );
}
