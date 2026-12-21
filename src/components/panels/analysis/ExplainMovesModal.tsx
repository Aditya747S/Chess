import { Portal, ScrollArea } from "@mantine/core";
import { IconAlertCircle, IconInfoCircle, IconRefresh } from "@tabler/icons-react";
import { invoke } from "@tauri-apps/api/core";
import { isNormal } from "chessops";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { BestMoves, EngineOption, ScoreValue } from "@/bindings";
import {
  activeTabAtom,
  engineMovesFamily,
  enginesAtom,
  playingEngineIdsAtom,
} from "@/state/atoms";
import { coachShapeOverrideAtom, explainMovesOpenAtom } from "@/state/workbench";
import { positionFromFen } from "@/utils/chessops";
import {
  classifyMoveQuality,
  describeMove,
  listAllLegalMoves,
  type MoveQuality,
} from "@/utils/coach";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import { rulesFromVariant, variantInfo } from "@/utils/variants";
import { formatScore } from "@/utils/score";
import classes from "./ExplainMovesModal.module.css";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

interface CoachMoveAnalysis {
  uci: string;
  san: string;
  multipv: number;
  depth: number;
  nodes: number;
  scoreType: "cp" | "mate";
  scoreValue: number;
  sanMoves: string[];
  uciMoves: string[];
  isCapture: boolean;
  isCheck: boolean;
  isCheckmate: boolean;
  isPromotion: boolean;
  isCastling: boolean;
  tags: string[];
}

interface ExplainAllMovesResult {
  fen: string;
  totalLegalMoves: number;
  analyzedCount: number;
  depth: number;
  moves: CoachMoveAnalysis[];
}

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
  { label: string; dotClass: string; scoreClass: string }
> = {
  best: { label: "Best", dotClass: classes.dotBest, scoreClass: classes.scoreBest },
  sacrifice: {
    label: "Sacrifice",
    dotClass: classes.dotSacrifice,
    scoreClass: classes.scoreSacrifice,
  },
  good: { label: "Good", dotClass: classes.dotGood, scoreClass: classes.scoreGood },
  inaccuracy: {
    label: "Inaccuracy",
    dotClass: classes.dotInaccuracy,
    scoreClass: classes.scoreInaccuracy,
  },
  mistake: {
    label: "Mistake",
    dotClass: classes.dotMistake,
    scoreClass: classes.scoreMistake,
  },
  blunder: {
    label: "Blunder",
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

export function ExplainMovesModal({
  fen,
  engineKey,
  variant,
}: {
  fen: string;
  engineKey?: string;
  variant?: string | null;
}) {
  const [opened, setOpened] = useAtom(explainMovesOpenAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);
  const playingIds = useAtomValue(playingEngineIdsAtom);
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  // Explain Moves belongs to the engine under test: prefer the engine playing
  // this game, then any loaded local engine.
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

  // Pull any live engine lines already computed in EvalListener
  const cachedBestLines: BestMoves[] = useMemo(() => {
    return engineMovesMap.get(engineKey ?? `${fen}:`) ?? [];
  }, [engineMovesMap, engineKey, fen]);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ExplainAllMovesResult | null>(null);
  const [hoveredUci, setHoveredUci] = useState<string | null>(null);
  const [filterQuality, setFilterQuality] = useState<MoveQuality | "all">("all");
  const requestIdRef = useRef(0);

  const runAnalysis = useCallback(async () => {
    if (!IS_TAURI || !localEngine || localEngine.type !== "local") return;
    const variantRules = rulesFromVariant(variant);
    if (!(await engineCanPlayVariant(localEngine, variant ?? "standard", fen))) {
      setResult(null);
      setError(
        `${localEngine.name} does not advertise support for ${variantInfo(variant).label}. Pick a kibitzer with UCI_Variant support for this variant.`,
      );
      return;
    }
    const reqId = ++requestIdRef.current;
    setLoading(true);
    setError(null);
    setResult(null);
    try {
      const options: EngineOption[] = (localEngine.settings ?? [])
        .filter(
          (s) => s.name !== "MultiPV" && s.name.toLowerCase() !== "uci_variant",
        )
        .map((s) => ({
          name: s.name,
          value: s.value?.toString() ?? "",
        }));
      if (variantRules !== "chess") {
        options.push({ name: "UCI_Variant", value: variantRules });
      }
      const res = await invoke<ExplainAllMovesResult>("analyze_all_moves", {
        fen,
        enginePath: localEngine.path,
        options,
        limit: 12,
        movetimeMs: 1200,
        depth: null,
      });
      // Ignore stale responses if the user already played another move
      if (reqId === requestIdRef.current) {
        setResult(res);
      }
    } catch (err) {
      if (reqId === requestIdRef.current) {
        setError(String(err));
      }
    } finally {
      if (reqId === requestIdRef.current) {
        setLoading(false);
      }
    }
  }, [fen, localEngine, variant]);

  useEffect(() => {
    if (!opened) {
      requestIdRef.current += 1;
      setCoachShapes([]);
      setHoveredUci(null);
      return;
    }
    setCoachShapes([]);
    setHoveredUci(null);
    setFilterQuality("all");
    if (IS_TAURI && localEngine) {
      void runAnalysis();
    } else {
      setResult(null);
    }
  }, [opened, fen, localEngine, runAnalysis, setCoachShapes]);

  const [pos] = useMemo(() => positionFromFen(fen, variant), [fen, variant]);

  const rows: DisplayMoveRow[] = useMemo(() => {
    if (!pos) return [];
    const turn = pos.turn;

    if (result && result.moves.length > 0) {
      const bestScore: ScoreValue = {
        type: result.moves[0].scoreType,
        value: result.moves[0].scoreValue,
      };
      return result.moves.map((m) => {
        const from = m.uci.slice(0, 2);
        const to = m.uci.slice(2, 4);
        const scoreObj: ScoreValue = { type: m.scoreType, value: m.scoreValue };
        const legal = listAllLegalMoves(pos, variant).find(
          (lm) =>
            isNormal(lm) &&
            lm.from === (from.charCodeAt(1) - 49) * 8 + (from.charCodeAt(0) - 97) &&
            lm.to === (to.charCodeAt(1) - 49) * 8 + (to.charCodeAt(0) - 97),
        );
        const desc = legal ? describeMove(pos, legal) : null;
        const quality = classifyMoveQuality(scoreObj, bestScore, turn, desc ?? undefined);
        return {
          uci: m.uci,
          san: m.san || desc?.san || m.uci,
          from,
          to,
          quality,
          scoreText: formatScore(scoreObj),
          depth: m.depth,
          pv: m.sanMoves.slice(0, 5).join(" "),
          reason: desc?.reason ?? (m.tags.length > 0 ? m.tags.join(", ") : "Engine candidate"),
          tags: desc?.tags ?? m.tags,
        };
      });
    }

    if (cachedBestLines.length > 0) {
      const bestScore = cachedBestLines[0].score.value;
      return cachedBestLines.map((line) => {
        const uci = line.uciMoves[0] ?? "";
        const from = uci.slice(0, 2);
        const to = uci.slice(2, 4);
        const legal = listAllLegalMoves(pos, variant).find(
          (lm) =>
            isNormal(lm) &&
            lm.from === (from.charCodeAt(1) - 49) * 8 + (from.charCodeAt(0) - 97) &&
            lm.to === (to.charCodeAt(1) - 49) * 8 + (to.charCodeAt(0) - 97),
        );
        const desc = legal ? describeMove(pos, legal) : null;
        const quality = classifyMoveQuality(line.score.value, bestScore, turn, desc ?? undefined);
        return {
          uci,
          san: line.sanMoves[0] ?? desc?.san ?? uci,
          from,
          to,
          quality,
          scoreText: formatScore(line.score.value),
          depth: line.depth,
          pv: line.sanMoves.slice(0, 5).join(" "),
          reason: desc?.reason ?? "Engine candidate",
          tags: desc?.tags ?? [],
        };
      });
    }

    return [];
  }, [pos, result, cachedBestLines]);

  const positionalFallbackRows: DisplayMoveRow[] = useMemo(() => {
    if (!pos || rows.length > 0) return [];
    const legalMoves = listAllLegalMoves(pos, variant);
    return legalMoves.slice(0, 24).map((lm) => {
      const desc = describeMove(pos, lm);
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
  }, [pos, rows.length]);

  const activeRows = rows.length > 0 ? rows : positionalFallbackRows;

  const grouped = useMemo(() => {
    const map = new Map<MoveQuality, DisplayMoveRow[]>();
    for (const q of GROUP_ORDER) map.set(q, []);
    for (const row of activeRows) {
      map.get(row.quality)?.push(row);
    }
    return GROUP_ORDER.filter(
      (q) =>
        (map.get(q)?.length ?? 0) > 0 &&
        (filterQuality === "all" || filterQuality === q),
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
  void activeTab;

  if (!opened) return null;

  return (
    <Portal target="#explainMoves">
      <aside aria-label="Explain All Moves" className={classes.panel}>
        <div className={classes.header}>
          <div className={classes.turnIndicator}>
            <span
              className={`${classes.turnSwatch} ${
                sideToMove === "White" ? classes.turnSwatchWhite : classes.turnSwatchBlack
              }`}
              aria-hidden="true"
            />
            <span className={classes.turnLabel}>{sideToMove} to move</span>
          </div>
          {loading ? (
            <span className={classes.metaText}>
              Analyzing with {localEngine?.name ?? "engine"}…
            </span>
          ) : result ? (
            <span className={classes.metaText} title={localEngine?.name ?? "engine"}>
              d{result.depth} · {result.analyzedCount}/{result.totalLegalMoves} moves
            </span>
          ) : hasEngineData ? (
            <span className={classes.metaText}>Live engine lines</span>
          ) : (
            <span className={classes.metaText}>No engine</span>
          )}
        </div>

        {!loading && hasEngineData && (
          <div className={classes.filterBar} role="group" aria-label="Filter moves by quality">
            <button
              type="button"
              aria-pressed={filterQuality === "all"}
              className={`${classes.filterChip} ${
                filterQuality === "all" ? classes.filterChipActive : ""
              }`}
              onClick={() => setFilterQuality("all")}
            >
              <span>All</span>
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
                  className={`${classes.filterChip} ${
                    isActive ? classes.filterChipActive : ""
                  }`}
                  onClick={() => setFilterQuality(q)}
                >
                  <span
                    className={`${classes.qualityDot} ${QUALITY_META[q].dotClass}`}
                    aria-hidden="true"
                  />
                  <span>{QUALITY_META[q].label}</span>
                  <span className={classes.filterCount}>{count}</span>
                </button>
              );
            })}
          </div>
        )}

        <ScrollArea className={classes.scrollArea} offsetScrollbars scrollbarSize={6}>
          {loading && (
            <div className={classes.skeletonWrap} aria-live="polite" aria-busy="true">
              {[0, 1, 2, 3, 4].map((idx) => (
                <div key={idx} className={classes.skeletonRow}>
                  <div className={classes.skeletonTop}>
                    <div className={classes.skeletonBar} style={{ width: "22%" }} />
                    <div className={classes.skeletonBar} style={{ width: "16%" }} />
                  </div>
                  <div className={classes.skeletonBar} style={{ width: `${78 - idx * 6}%`, height: 8 }} />
                </div>
              ))}
            </div>
          )}

          {!loading && error && (
            <div className={`${classes.notice} ${classes.noticeError}`} role="alert">
              <IconAlertCircle size={15} className={classes.noticeIcon} />
              <div>
                <div className={classes.noticeTitle}>Analysis failed</div>
                <div>{error}</div>
              </div>
            </div>
          )}

          {!loading && !hasEngineData && (
            <div className={classes.notice}>
              <IconInfoCircle size={15} className={classes.noticeIcon} />
              <div>
                Showing tactical and positional tags only. Load a local UCI engine for
                scored MultiPV lines.
              </div>
            </div>
          )}

          {!loading && activeRows.length === 0 && !error && (
            <div className={classes.emptyState}>No candidate moves available for this position.</div>
          )}

          {!loading &&
            activeRows.length > 0 &&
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
                      <span className={classes.groupLabel}>{meta.label}</span>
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
                        className={`${classes.moveRow} ${
                          isActive ? classes.moveRowActive : ""
                        }`}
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
          <button
            type="button"
            className={classes.actionBtn}
            disabled={loading || !IS_TAURI || !localEngine}
            onClick={() => void runAnalysis()}
          >
            <IconRefresh size={12} className={loading ? classes.spin : undefined} />
            <span>Re-analyze</span>
          </button>
          <span className={classes.footerHint}>Updates on every move</span>
        </div>
      </aside>
    </Portal>
  );
}
