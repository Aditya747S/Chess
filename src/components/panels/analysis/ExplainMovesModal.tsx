import { Portal, ScrollArea } from "@mantine/core";
import { IconInfoCircle } from "@tabler/icons-react";
import { atom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { BestMoves, EngineOption, GoMode, ScoreValue } from "@/bindings";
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

interface RestoreEntry {
  engine: LocalEngine;
  tab: string;
  fen: string;
  moves: string[];
  go: GoMode;
  restoreOptions: EngineOption[];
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
 * Explains the lines all active local engines are producing. While open it
 * drives those processes with MultiPV at the legal-move maximum and restores
 * their previous options on close.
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
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);
  const playingIds = useAtomValue(playingEngineIdsAtom);
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  const setExplainOwner = useSetAtom(explainEngineOwnerAtom);

  // Every loaded or playing local process is an active engine, including the
  // opponent engine in a game and any other engine started from the engines panel.
  const activeEngines = useMemo(
    () =>
      (engines ?? []).filter(
        (e): e is LocalEngine =>
          e.type === "local" && (Boolean(e.loaded) || playingIds.has(e.id)),
      ),
    [engines, playingIds],
  );

  const engineSettings = useAtomValue(
    useMemo(
      () =>
        atom((get) =>
          activeEngines.map((engine) => ({
            engine,
            settings: get(
              tabEngineSettingsFamily({
                tab: activeTab ?? "",
                engineId: engine.id,
                defaultSettings: engine.settings ?? undefined,
                defaultGo: engine.go ?? undefined,
                defaultEnabled: isKibitzerInstance(engine.id),
              }),
            ),
          })),
        ),
      [activeEngines, activeTab],
    ),
  );

  const engineData = useAtomValue(
    useMemo(
      () =>
        atom((get) =>
          activeEngines.map((engine) => ({
            engine,
            moves: get(engineMovesFamily({ tab: activeTab ?? "", engine: engine.id })),
            progress: get(engineProgressFamily({ tab: activeTab ?? "", engine: engine.id })),
          })),
        ),
      [activeEngines, activeTab],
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

  const overrideRef = useRef<Map<string, RestoreEntry>>(new Map());
  // One engine request at a time: rapid FEN changes must not interleave
  // setoption/go commands, or MultiPV ends up on the wrong value.
  const requestSeqRef = useRef(0);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const enqueueEngineRequest = useCallback((job: () => Promise<void>) => {
    queueRef.current = queueRef.current.then(job, job);
  }, []);

  const restoreEngine = useCallback(() => {
    const previous = overrideRef.current;
    overrideRef.current = new Map();
    requestSeqRef.current++;
    setExplainOwner(null);
    if (previous.size === 0) return;
    enqueueEngineRequest(async () => {
      for (const entry of previous.values()) {
        await getBestMoves(entry.engine, entry.tab, entry.go, {
          fen: entry.fen,
          moves: entry.moves,
          extraOptions: entry.restoreOptions,
        });
      }
    });
  }, [enqueueEngineRequest, setExplainOwner]);

  useEffect(() => {
    if (!opened) return;
    const tab = activeTab;
    if (!tab || activeEngines.length === 0) {
      restoreEngine();
      return;
    }

    const seq = ++requestSeqRef.current;
    const enginesToDrive = activeEngines;
    const engineIds = enginesToDrive.map((engine) => engine.id);
    const settingsById = new Map(engineSettings.map((entry) => [entry.engine.id, entry.settings]));

    void (async () => {
      const configs = await Promise.all(
        enginesToDrive.map((engine) => getEngineConfigCached(engine.path).catch(() => null)),
      );
      if (seq !== requestSeqRef.current) return;

      const requests = enginesToDrive.map((engine, index) => {
        const settings = settingsById.get(engine.id);
        const baseOptions: EngineOption[] = (settings?.settings ?? [])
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

        const config = configs[index];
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
        return {
          engine,
          go: settings?.go ?? ({ t: "Infinite" } as GoMode),
          restoreOptions,
          explainOptions,
        };
      });

      const next = new Map<string, RestoreEntry>();
      for (const req of requests) {
        next.set(req.engine.id, {
          engine: req.engine,
          tab,
          fen: searchFenValue,
          moves: resolvedSearchMoves,
          go: req.go,
          restoreOptions: req.restoreOptions,
        });
      }

      enqueueEngineRequest(async () => {
        if (seq !== requestSeqRef.current) return;
        setExplainOwner({ tab, engines: engineIds });
        const previousEntries = overrideRef.current;
        for (const [id, entry] of previousEntries) {
          if (seq !== requestSeqRef.current) return;
          if (!engineIds.includes(id)) {
            await getBestMoves(entry.engine, entry.tab, entry.go, {
              fen: entry.fen,
              moves: entry.moves,
              extraOptions: entry.restoreOptions,
            });
          }
        }
        if (seq !== requestSeqRef.current) return;
        overrideRef.current = next;
        for (const req of requests) {
          if (seq !== requestSeqRef.current) return;
          await getBestMoves(req.engine, tab, req.go, {
            fen: searchFenValue,
            moves: resolvedSearchMoves,
            extraOptions: req.explainOptions,
          });
        }
      });
    })();
  }, [
    opened,
    fen,
    searchFenValue,
    resolvedSearchMoves,
    activeEngines,
    engineSettings,
    activeTab,
    variant,
    legalMoveCount,
    enqueueEngineRequest,
    restoreEngine,
    setExplainOwner,
  ]);

  useEffect(() => {
    if (opened) return;
    restoreEngine();
  }, [opened, restoreEngine]);

  useEffect(() => () => restoreEngine(), [restoreEngine]);

  const linesKey = engineKey ?? `${searchFenValue}:${resolvedSearchMoves.join(",")}`;

  const rowsByEngine = useMemo(() => {
    const result = new Map<string, DisplayMoveRow[]>();
    if (!pos) return result;
    const turn = pos.turn;
    // Engine scores are White-POV; show them from the side to move.
    const pov = turn === "black" ? -1 : 1;
    const toPov = (score: ScoreValue): ScoreValue =>
      pov === 1 ? score : { type: score.type, value: -score.value };

    for (const data of engineData) {
      const liveLines: BestMoves[] =
        data.moves.get(linesKey) ?? data.moves.get(`${fen}:`) ?? [];
      if (liveLines.length === 0) {
        result.set(data.engine.id, []);
        continue;
      }
      const bestScore = liveLines[0].score.value;
      result.set(
        data.engine.id,
        liveLines.map((line) => {
          const uci = line.uciMoves[0] ?? "";
          const desc = descriptorByUci.get(uci) ?? null;
          const quality = classifyMoveQuality(
            line.score.value,
            bestScore,
            turn,
            desc ?? undefined,
          );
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
        }),
      );
    }
    return result;
  }, [pos, engineData, linesKey, fen, descriptorByUci, t]);

  const allRows = useMemo(
    () => [...rowsByEngine.values()].flat(),
    [rowsByEngine],
  );
  const hasEngineData = allRows.length > 0;

  const groupedByEngine = useMemo(() => {
    const map = new Map<string, { quality: MoveQuality; items: DisplayMoveRow[] }[]>();
    for (const [engineId, rows] of rowsByEngine) {
      map.set(engineId, groupRows(rows, filterQuality));
    }
    return map;
  }, [rowsByEngine, filterQuality]);

  const positionalFallbackRows: DisplayMoveRow[] = useMemo(() => {
    if (!pos || allRows.length > 0) return [];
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
  }, [pos, allRows.length, descriptors]);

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
    });

  const engineRunning = engineData.some((data) => data.progress < 100);
  const firstEngine = activeEngines[0] ?? null;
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
            {!firstEngine
              ? t("ExplainMoves.NoEngine")
              : !engineRunning
                ? t("ExplainMoves.EngineStopped")
                : hasEngineData
                  ? t("ExplainMoves.LiveLines")
                  : t("ExplainMoves.WaitingFor", { engine: firstEngine.name })}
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
              <span className={classes.filterCount}>{allRows.length}</span>
            </button>
            {GROUP_ORDER.filter((q) => allRows.some((r) => r.quality === q)).map((q) => {
              const count = allRows.filter((r) => r.quality === q).length;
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

          {hasEngineData &&
            engineData.map(({ engine, progress }) => {
              const rows = rowsByEngine.get(engine.id) ?? [];
              const groups = groupedByEngine.get(engine.id) ?? [];
              const running = progress < 100;
              return (
                <section key={engine.id} className={classes.engineSection}>
                  <div className={classes.engineHeader}>
                    <span className={classes.engineName}>{engine.name}</span>
                    <span className={classes.engineStatus}>
                      {running
                        ? rows.length > 0
                          ? t("ExplainMoves.LiveLines")
                          : t("ExplainMoves.WaitingFor", { engine: engine.name })
                        : t("ExplainMoves.EngineStopped")}
                    </span>
                  </div>
                  {rows.length === 0 ? (
                    <div className={classes.engineWaiting}>
                      {t("ExplainMoves.WaitingFor", { engine: engine.name })}
                    </div>
                  ) : (
                    renderGroups(groups)
                  )}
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
