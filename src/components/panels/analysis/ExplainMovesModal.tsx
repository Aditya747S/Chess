import { Portal, ScrollArea } from "@mantine/core";
import { IconInfoCircle } from "@tabler/icons-react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { BestMoves, EngineOption, GoMode, ScoreValue } from "@/bindings";
import {
  activeTabAtom,
  engineMovesFamily,
  engineProgressFamily,
  enginesAtom,
  playingEngineIdsAtom,
  primaryKibitzerFamily,
  tabEngineSettingsFamily,
} from "@/state/atoms";
import {
  coachShapeOverrideAtom,
  explainEngineOwnerAtom,
  explainMovesOpenAtom,
} from "@/state/workbench";
import { positionFromFen } from "@/utils/chessops";
import {
  classifyMoveQuality,
  describeMove,
  listAllLegalMoves,
  type MoveQuality,
} from "@/utils/coach";
import { getEngineConfigCached } from "@/utils/engineCapabilities";
import { getBestMoves, type LocalEngine } from "@/utils/engines";
import { isKibitzerInstance } from "@/utils/kibitzers";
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

/**
 * Explains the lines the tab's engine is currently producing. It never sends
 * anything to the engine, so an infinite analysis or a game keeps calculating
 * while the panel updates.
 */
export function ExplainMovesModal({
  fen,
  engineKey,
  variant,
}: {
  fen: string;
  engineKey?: string;
  variant?: string | null;
}) {
  const { t } = useTranslation();
  const opened = useAtomValue(explainMovesOpenAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);
  const playingIds = useAtomValue(playingEngineIdsAtom);
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  const setExplainOwner = useSetAtom(explainEngineOwnerAtom);
  // Prefer the engine playing this game, then any loaded local engine.
  const localEngine = useMemo(() => {
    const local = (engines ?? []).filter((e) => e.type === "local");
    return (
      local.find((e) => playingIds.has(e.id) && e.loaded) ??
      local.find((e) => playingIds.has(e.id)) ??
      local.find((e) => e.loaded) ??
      local[0] ??
      null
    );
  }, [engines, playingIds]);

  const engineMovesMap = useAtomValue(
    engineMovesFamily({
      tab: activeTab ?? "",
      engine: localEngine?.id ?? "",
    }),
  );
  // The analysis board may stream lines from a different (kibitzer) engine.
  const primaryEngine = useAtomValue(primaryKibitzerFamily(variant));
  const primaryEngineMovesMap = useAtomValue(
    engineMovesFamily({
      tab: activeTab ?? "",
      engine: primaryEngine?.id ?? "",
    }),
  );

  // The engine whose process produces the explanations: a kibitzer that is not
  // playing the game first, then the engine playing it, then any local engine.
  const targetEngine = useMemo(() => {
    if (primaryEngine && !playingIds.has(primaryEngine.id)) return primaryEngine;
    if (localEngine && !playingIds.has(localEngine.id)) return localEngine;
    return primaryEngine ?? localEngine;
  }, [playingIds, localEngine, primaryEngine]);

  const [tabSettings] = useAtom(
    tabEngineSettingsFamily({
      tab: activeTab ?? "",
      engineId: targetEngine?.id ?? "",
      defaultSettings: targetEngine?.settings ?? undefined,
      defaultGo: targetEngine?.go ?? undefined,
      defaultEnabled: targetEngine ? isKibitzerInstance(targetEngine.id) : false,
    }),
  );

  // The shared engine process streams its MultiPV lines into these atoms.
  // Prefer the engine that is actually producing the explanations.
  const linesKey = engineKey ?? `${fen}:`;
  const localLines = engineMovesMap.get(`${fen}:`) ?? engineMovesMap.get(linesKey);
  const primaryLines = primaryEngineMovesMap.get(`${fen}:`) ?? primaryEngineMovesMap.get(linesKey);
  const preferPrimary = Boolean(primaryEngine) && targetEngine?.id === primaryEngine?.id;
  const liveLines: BestMoves[] = useMemo(
    () =>
      preferPrimary
        ? primaryLines?.length
          ? primaryLines
          : (localLines ?? [])
        : localLines?.length
          ? localLines
          : (primaryLines ?? []),
    [preferPrimary, localLines, primaryLines],
  );

  // A finished search reports 100% progress. The panel is only an observer:
  // when the main engine stops, the explanations stop updating with it.
  const localProgress = useAtomValue(
    engineProgressFamily({ tab: activeTab ?? "", engine: localEngine?.id ?? "" }),
  );
  const primaryProgress = useAtomValue(
    engineProgressFamily({ tab: activeTab ?? "", engine: primaryEngine?.id ?? "" }),
  );
  const sourceProgress = preferPrimary
    ? primaryLines?.length
      ? primaryProgress
      : localProgress
    : localLines?.length
      ? localProgress
      : primaryLines?.length
        ? primaryProgress
        : Math.min(localProgress, primaryProgress);
  const engineRunning = sourceProgress < 100;

  const [hoveredUci, setHoveredUci] = useState<string | null>(null);
  const [filterQuality, setFilterQuality] = useState<MoveQuality | "all">("all");

  useEffect(() => {
    if (!opened) {
      setCoachShapes([]);
      setHoveredUci(null);
      return;
    }
    setCoachShapes([]);
    setHoveredUci(null);
    setFilterQuality("all");
  }, [opened, fen, setCoachShapes]);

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

  // While explanations are open, restart the shared search with MultiPV at the
  // effective maximum (one line per legal move). Closing restores the tab's
  // original engine options.
  const overrideRef = useRef<{
    engine: LocalEngine;
    tab: string;
    fen: string;
    go: GoMode;
    restoreOptions: EngineOption[];
  } | null>(null);
  // One engine request at a time: rapid FEN changes must not interleave
  // setoption/go commands, or MultiPV ends up on the wrong value.
  const requestSeqRef = useRef(0);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const enqueueEngineRequest = useCallback((job: () => Promise<void>) => {
    queueRef.current = queueRef.current.then(job, job);
  }, []);

  useEffect(() => {
    if (!opened) return;
    const engine = targetEngine;
    const tab = activeTab;
    if (!engine || engine.type !== "local" || !tab) return;
    // A running game owns the engine playing it. Driving that process stops the
    // game's search and can leave the engine waiting forever. A kibitzer instance
    // is a separate process, so it stays usable while the game runs.
    if (playingIds.has(engine.id)) {
      overrideRef.current = null;
      requestSeqRef.current++;
      setExplainOwner(null);
      return;
    }

    const seq = ++requestSeqRef.current;
    const baseOptions: EngineOption[] = (tabSettings.settings ?? [])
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

    void (async () => {
      const config = await getEngineConfigCached(engine.path);
      if (seq !== requestSeqRef.current) return;

      let engineMax = legalMoveCount;
      const multipvOption = config?.options.find(
        (o) => o.type === "spin" && o.value.name.toLowerCase() === "multipv",
      );
      if (multipvOption?.type === "spin" && multipvOption.value.max !== null) {
        engineMax = Number(multipvOption.value.max);
      }
      // The reader only completes a set when all requested lines arrive, so
      // never ask for more than the engine can produce.
      const maxPv = Math.max(1, Math.min(engineMax, legalMoveCount));
      const explainOptions: EngineOption[] = [
        ...baseOptions.filter((o) => o.name.toLowerCase() !== "multipv"),
        ...variantOptions,
        { name: "MultiPV", value: String(maxPv) },
      ];

      enqueueEngineRequest(async () => {
        if (seq !== requestSeqRef.current) return;
        // Claim the process so the board's analysis stops restarting this search.
        setExplainOwner({ tab, engine: engine.id });
        const previous = overrideRef.current;
        overrideRef.current = { engine, tab, fen, go: tabSettings.go, restoreOptions };
        if (previous && previous.engine.id !== engine.id) {
          await getBestMoves(previous.engine, previous.tab, previous.go, {
            fen: previous.fen,
            moves: [],
            extraOptions: previous.restoreOptions,
          });
        }
        await getBestMoves(engine, tab, tabSettings.go, {
          fen,
          moves: [],
          extraOptions: explainOptions,
        });
      });
    })();
  }, [
    opened,
    fen,
    targetEngine,
    activeTab,
    tabSettings,
    variant,
    legalMoveCount,
    playingIds,
    enqueueEngineRequest,
  ]);

  const restoreEngine = useCallback(() => {
    const previous = overrideRef.current;
    overrideRef.current = null;
    requestSeqRef.current++;
    setExplainOwner(null);
    if (!previous) return;
    enqueueEngineRequest(async () => {
      await getBestMoves(previous.engine, previous.tab, previous.go, {
        fen: previous.fen,
        moves: [],
        extraOptions: previous.restoreOptions,
      });
    });
  }, [enqueueEngineRequest]);

  useEffect(() => {
    if (opened) return;
    restoreEngine();
  }, [opened, restoreEngine]);

  useEffect(() => () => restoreEngine(), [restoreEngine]);

  const rows: DisplayMoveRow[] = useMemo(() => {
    if (!pos || liveLines.length === 0) return [];
    const turn = pos.turn;
    // Engine scores are White-POV; show them from the side to move.
    const pov = turn === "black" ? -1 : 1;
    const toPov = (score: ScoreValue): ScoreValue =>
      pov === 1 ? score : { type: score.type, value: -score.value };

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
  }, [pos, liveLines, descriptorByUci, t]);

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

  const activeRows = rows.length > 0 ? rows : positionalFallbackRows;

  const grouped = useMemo(() => {
    const map = new Map<MoveQuality, DisplayMoveRow[]>();
    for (const q of GROUP_ORDER) map.set(q, []);
    for (const row of activeRows) {
      map.get(row.quality)?.push(row);
    }
    return GROUP_ORDER.filter(
      (q) => (map.get(q)?.length ?? 0) > 0 && (filterQuality === "all" || filterQuality === q),
    ).map((q) => ({
      quality: q,
      items: map.get(q)!,
    }));
  }, [activeRows, filterQuality]);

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

  const hasEngineData = rows.length > 0;
  const sideToMove = pos?.turn === "black" ? "Black" : "White";

  if (!opened) return null;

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
          <span className={classes.metaText}>
            {!localEngine
              ? t("ExplainMoves.NoEngine")
              : !engineRunning
                ? t("ExplainMoves.EngineStopped")
                : hasEngineData
                  ? t("ExplainMoves.LiveLines")
                  : t("ExplainMoves.WaitingFor", { engine: localEngine.name })}
          </span>
        </div>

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

          {activeRows.length === 0 && (
            <div className={classes.emptyState}>{t("ExplainMoves.NoCandidates")}</div>
          )}

          {activeRows.length > 0 &&
            grouped.map(({ quality, items }) => {
              const meta = QUALITY_META[quality];
              return (
                <section key={quality} className={classes.group}>
                  <div className={classes.groupHeader}>
                    <span className={classes.groupLabelWrap}>
                      <span
                        className={`${classes.qualityDot} ${meta.dotClass}`}
                        aria-hidden="true"
                      />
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
                            <span
                              className={`${classes.qualityDot} ${meta.dotClass}`}
                              aria-hidden="true"
                            />
                            <span className={classes.moveSan}>{row.san}</span>
                          </span>
                          <span className={classes.scoreMeta}>
                            <span className={`${classes.scoreValue} ${meta.scoreClass}`}>
                              {row.scoreText}
                            </span>
                            {row.depth > 0 && (
                              <span className={classes.depthLabel}>d{row.depth}</span>
                            )}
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
            })}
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
