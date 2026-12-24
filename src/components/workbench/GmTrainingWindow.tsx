import { IconBulb, IconChessKnight, IconRefresh, IconRobot, IconTrophy } from "@tabler/icons-react";
import type { DrawShape } from "@lichess-org/chessground/draw";
import type { Key } from "@lichess-org/chessground/types";
import { makeUci, parseSquare, parseUci, squareRank, type Square } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { INITIAL_FEN, makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { useAtomValue } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { BestMoves } from "@/bindings";
import { Chessground } from "@/chessground/Chessground";
import { enginesAtom } from "@/state/atoms";
import { gmTabConfigAtom, useTrainingTabConfig } from "@/state/trainingTabs";
import { positionFromFen } from "@/utils/chessops";
import { getBestMoves, killEngine, stopEngine, type LocalEngine } from "@/utils/engines";
import {
  filterGamesBySide,
  gamesMatchingMoves,
  loadGmGames,
  mostCommonMove,
  moveFrequency,
  randomMove,
  type GmGame,
  type GmSide,
} from "@/utils/gmGames";
import { formatScore } from "@/utils/score";
import PromotionModal from "../boards/PromotionModal";
import {
  TrainingActions,
  TrainingBoard,
  TrainingButton,
  TrainingConfigMissing,
  TrainingEmpty,
  TrainingSection,
  TrainingSegmented,
  TrainingSkeleton,
  TrainingStat,
  TrainingStats,
  TrainingTabLayout,
  TrainingTag,
} from "./TrainingTabLayout";
import { readGmCollection, TrainingSetupModal } from "./TrainingSetupModal";
import classes from "./GmTrainingWindow.module.css";

const RECORD_KEY = "gm-training-record-v1";

interface GmRecord {
  games: number;
  points: number;
  moves: number;
  hints: number;
}

const EMPTY_RECORD: GmRecord = { games: 0, points: 0, moves: 0, hints: 0 };

interface DrillState {
  pool: GmGame[];
  history: string[];
  sans: string[];
  fen: string;
  outOfBook: boolean;
  finished: boolean;
  lastMove: string | null;
  counted: boolean;
}

function readRecords(): Record<string, GmRecord> {
  if (typeof localStorage === "undefined") return {};
  try {
    const raw = localStorage.getItem(RECORD_KEY);
    return raw ? (JSON.parse(raw) as Record<string, GmRecord>) : {};
  } catch {
    return {};
  }
}

function playUci(fen: string, uci: string): { fen: string; san: string } | null {
  const [position] = positionFromFen(fen);
  const move = parseUci(uci);
  if (!position || !move || !position.isLegal(move)) return null;
  const san = makeSan(position, move);
  position.play(move);
  return { fen: makeFen(position.toSetup()), san };
}

function createDrill(pool: GmGame[], side: GmSide): DrillState {
  const base: DrillState = {
    pool,
    history: [],
    sans: [],
    fen: INITIAL_FEN,
    outOfBook: false,
    finished: pool.length === 0,
    lastMove: null,
    counted: false,
  };
  if (side !== "black") return base;

  const reply = randomMove(pool, 0);
  const played = reply ? playUci(INITIAL_FEN, reply) : null;
  if (!reply || !played) return base;

  const history = [reply];
  return {
    ...base,
    pool: gamesMatchingMoves(pool, history),
    history,
    sans: [played.san],
    fen: played.fen,
    lastMove: reply,
  };
}

function afterUserMove(drill: DrillState, uci: string): DrillState | null {
  const played = playUci(drill.fen, uci);
  if (!played) return null;

  const history = [...drill.history, uci];
  const sans = [...drill.sans, played.san];
  const pool = gamesMatchingMoves(drill.pool, history);
  if (pool.length === 0) {
    return {
      ...drill,
      pool,
      history,
      sans,
      fen: played.fen,
      outOfBook: true,
      finished: false,
      lastMove: uci,
      counted: true,
    };
  }

  const reply = randomMove(pool, history.length);
  if (!reply) {
    return {
      ...drill,
      pool,
      history,
      sans,
      fen: played.fen,
      outOfBook: false,
      finished: true,
      lastMove: uci,
      counted: true,
    };
  }

  const replied = playUci(played.fen, reply);
  if (!replied) {
    return {
      ...drill,
      pool: [],
      history,
      sans,
      fen: played.fen,
      outOfBook: true,
      finished: false,
      lastMove: uci,
      counted: true,
    };
  }

  const nextHistory = [...history, reply];
  const nextPool = gamesMatchingMoves(pool, nextHistory);
  return {
    ...drill,
    pool: nextPool,
    history: nextHistory,
    sans: [...sans, replied.san],
    fen: replied.fen,
    outOfBook: false,
    finished: nextPool.every((game) => game.moves.length <= nextHistory.length),
    lastMove: reply,
    counted: true,
  };
}

/**
 * The GM drill itself. `tabId` scopes its engine process so closing the owning
 * tab (releaseTab) kills it; `active` lets a Modal wrapper keep it mounted but
 * idle while closed.
 */
export function GmTrainingPanel({ tabId, active = true }: { tabId: string; active?: boolean }) {
  const { t } = useTranslation();
  const [config, setConfig] = useTrainingTabConfig(gmTabConfigAtom, tabId);
  const engines = useAtomValue(enginesAtom) ?? [];
  const engine = useMemo(() => {
    const locals = engines.filter((item): item is LocalEngine => item.type === "local");
    return locals.find((item) => item.loaded) ?? locals[0] ?? null;
  }, [engines]);

  const [pool, setPool] = useState<GmGame[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [drill, setDrill] = useState<DrillState | null>(null);
  const [hint, setHint] = useState<string | null>(null);
  const [engineLines, setEngineLines] = useState<BestMoves[]>([]);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [engineLoading, setEngineLoading] = useState(false);
  const [pendingPromotion, setPendingPromotion] = useState<{ from: Square; to: Square } | null>(
    null,
  );
  const [records, setRecords] = useState<Record<string, GmRecord>>(readRecords);
  // Invalidates an in-flight engine search when the drill, engine or window changes.
  const engineGeneration = useRef(0);
  const engineSearch = useRef<Promise<unknown> | null>(null);

  const gm = config?.gm ?? null;
  const side: GmSide = config?.side ?? "white";

  useEffect(() => {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(RECORD_KEY, JSON.stringify(records));
  }, [records]);

  const bumpRecord = useCallback(
    (update: (record: GmRecord) => GmRecord) => {
      if (!gm) return;
      setRecords((previous) => ({
        ...previous,
        [gm]: update(previous[gm] ?? EMPTY_RECORD),
      }));
    },
    [gm],
  );

  const beginDrill = useCallback((games: GmGame[], nextSide: GmSide) => {
    setDrill(createDrill(games, nextSide));
    setHint(null);
    setEngineLines([]);
    setEngineError(null);
  }, []);

  useEffect(() => {
    if (!active || !config) return;
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    void loadGmGames(config.gm, readGmCollection)
      .then((loaded) => {
        if (cancelled) return;
        const nextPool = config.gameKey
          ? loaded.filter((game) => game.xpv === config.gameKey)
          : filterGamesBySide(loaded, config.side);
        setPool(nextPool);
        beginDrill(nextPool, config.side);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setLoadError(reason instanceof Error ? reason.message : String(reason));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [active, config, beginDrill]);

  const [position] = useMemo(() => positionFromFen(drill?.fen ?? INITIAL_FEN), [drill?.fen]);
  const dests = useMemo(() => (position ? chessgroundDests(position) : undefined), [position]);
  const turn = position?.turn ?? "white";
  const userTurn = turn === side;
  const hintSan = useMemo(() => {
    if (!hint || !position) return null;
    const move = parseUci(hint);
    return move && position.isLegal(move) ? makeSan(position, move) : null;
  }, [hint, position]);
  const alternatives = useMemo(() => {
    if (!drill || drill.outOfBook) return [];
    const options = moveFrequency(drill.pool, drill.history.length).slice(0, 5);
    return options.map((option) => {
      const move = parseUci(option.move);
      const san = move && position?.isLegal(move) ? makeSan(position, move) : option.move;
      return { ...option, san };
    });
  }, [drill, position]);

  const shapes: DrawShape[] = hint
    ? [{ orig: hint.slice(0, 2) as Key, dest: hint.slice(2, 4) as Key, brush: "blue" }]
    : [];

  useEffect(() => {
    if (!active || !drill?.outOfBook || !engine) return;
    const generation = ++engineGeneration.current;
    const localEngine = engine;
    const isCurrent = () => generation === engineGeneration.current;
    setEngineLoading(true);
    setEngineError(null);
    const search = getBestMoves(
      localEngine,
      tabId,
      { t: "Time", c: 1200 },
      {
        fen: drill.fen,
        moves: [],
        extraOptions: [],
      },
    )
      .then((result) => {
        if (isCurrent() && result) setEngineLines(result[1]);
      })
      .catch((error: unknown) => {
        if (isCurrent()) setEngineError(error instanceof Error ? error.message : String(error));
      })
      .finally(() => {
        if (engineSearch.current !== search) return;
        engineSearch.current = null;
        if (isCurrent()) {
          setEngineLoading(false);
          return;
        }
        // The cleanup's stop->kill ran while this search was in flight, so it
        // may have spawned the process again after that kill. Sweep now.
        void killEngine(localEngine, tabId).catch(() => {});
      });
    engineSearch.current = search;
    return () => {
      // Invalidate the in-flight search, then release this tab's engine scope.
      engineGeneration.current++;
      void stopEngine(localEngine, tabId)
        .catch(() => {})
        .then(() => killEngine(localEngine, tabId))
        .catch(() => {});
    };
  }, [active, drill?.outOfBook, drill?.fen, engine, tabId]);

  const commitMove = useCallback(
    (uci: string) => {
      if (!drill) return;
      const top = mostCommonMove(drill.pool, drill.history.length);
      const next = afterUserMove(drill, uci);
      if (!next) return;
      setDrill(next);
      setHint(null);
      bumpRecord((record) => ({
        ...record,
        games: record.games + (drill.counted ? 0 : 1),
        moves: record.moves + 1,
        points: record.points + (top === uci ? 1 : 0),
      }));
    },
    [drill, bumpRecord],
  );

  const handleMove = (orig: Key, dest: Key) => {
    if (!drill || !position || !userTurn || drill.finished) return;
    const from = parseSquare(orig);
    const to = parseSquare(dest);
    if (from === undefined || to === undefined) return;
    const piece = position.board.get(from);
    if (piece?.role === "pawn" && (squareRank(to) === 0 || squareRank(to) === 7)) {
      setPendingPromotion({ from, to });
      return;
    }
    const move = parseUci(`${orig}${dest}`);
    if (move) commitMove(makeUci(move));
  };

  const showHint = () => {
    if (!drill || drill.outOfBook) return;
    const top = mostCommonMove(drill.pool, drill.history.length);
    if (!top) return;
    setHint(top);
    bumpRecord((record) => ({ ...record, hints: record.hints + 1 }));
  };

  if (!config) return <TrainingConfigMissing icon={<IconTrophy size={18} />} />;

  const record = records[config.gm] ?? EMPTY_RECORD;
  const hintRate = record.moves > 0 ? Math.round((record.hints * 100) / record.moves) : 0;
  const sideLabel = config.side === "white" ? t("Fen.White", "White") : t("Fen.Black", "Black");

  return (
    <TrainingTabLayout
      board={
        <TrainingBoard>
          <Chessground
            fen={drill?.fen ?? INITIAL_FEN}
            orientation={config.side}
            coordinates
            turnColor={turn}
            lastMove={
              drill?.lastMove
                ? [drill.lastMove.slice(0, 2) as Key, drill.lastMove.slice(2, 4) as Key]
                : undefined
            }
            drawable={{ enabled: false, visible: true, autoShapes: shapes }}
            movable={{
              free: false,
              color: drill && userTurn && !drill.finished ? config.side : undefined,
              dests,
              events: { after: handleMove },
            }}
          />
          <PromotionModal
            pendingMove={pendingPromotion}
            cancelMove={() => setPendingPromotion(null)}
            confirmMove={(promotion) => {
              const pending = pendingPromotion;
              setPendingPromotion(null);
              if (pending) commitMove(makeUci({ from: pending.from, to: pending.to, promotion }));
            }}
            turn={turn}
            orientation={config.side}
          />
        </TrainingBoard>
      }
    >
      <TrainingSection title={config.gm} action={<TrainingTag>{sideLabel}</TrainingTag>}>
        <TrainingTag>{t("Gm.Strategy", "Guess the GM move")}</TrainingTag>
      </TrainingSection>
      <TrainingSection title={t("Gm.Side", "Play as")}>
        <TrainingSegmented
          value={side}
          onChange={(value) => {
            const next: GmSide = value === "black" ? "black" : "white";
            setConfig((previous) => (previous ? { ...previous, side: next } : previous));
          }}
          ariaLabel={t("Gm.Side", "Play as")}
          options={[
            { value: "white", label: t("Fen.White") },
            { value: "black", label: t("Fen.Black") },
          ]}
        />
      </TrainingSection>
      {loading ? (
        <TrainingSkeleton rows={5} label={t("Gm.Loading", "Loading games…")} />
      ) : loadError ? (
        <TrainingEmpty
          icon={<IconTrophy size={18} />}
          title={t("Gm.LoadError", "Could not load the collection")}
        >
          {loadError}
        </TrainingEmpty>
      ) : pool.length === 0 ? (
        <TrainingEmpty
          icon={<IconTrophy size={18} />}
          title={t("Gm.NoGamesForSide", "This collection has no games for the selected side.")}
        />
      ) : drill ? (
        <>
          <TrainingSection title={t("Gm.Game", "Game")} icon={<IconChessKnight size={12} />}>
            <div className={classes.moveList}>
              {drill.sans.length > 0 ? (
                drill.sans.map((san, index) => (
                  <span key={`${index}-${san}`} className={classes.move}>
                    {index % 2 === 0 && (
                      <span className={classes.moveNumber}>{Math.floor(index / 2) + 1}.</span>
                    )}
                    {san}
                  </span>
                ))
              ) : (
                <span className={classes.movePlaceholder}>
                  {t("Gm.StartPosition", "Starting position")}
                </span>
              )}
            </div>
            <div className={classes.openingRow}>
              <IconChessKnight size={12} />
              <span className={classes.openingLabel}>{t("Gm.Opening", "Opening")}</span>
              <span className={classes.openingValue}>{drill.pool[0]?.opening ?? "–"}</span>
            </div>
          </TrainingSection>

          <TrainingSection title={t("Gm.Status", "Status")}>
            {drill.outOfBook ? (
              <>
                <div className={classes.notice} data-tone="warn">
                  <IconRobot size={13} />
                  <span>{t("Gm.BookLeft", "Out of the GM book. Engine analysis:")}</span>
                </div>
                {engineLoading && (
                  <span className={classes.muted}>
                    {t("Gm.EngineThinking", "Engine thinking…")}
                  </span>
                )}
                {engineError && <span className={classes.error}>{engineError}</span>}
                {!engine && (
                  <span className={classes.muted}>
                    {t("Gm.NoEngine", "No local engine available for analysis.")}
                  </span>
                )}
                <div className={classes.engineLines}>
                  {engineLines.slice(0, 3).map((line, index) => (
                    <div
                      key={`${line.multipv}-${line.uciMoves[0]}-${index}`}
                      className={classes.engineLine}
                    >
                      <TrainingTag tone="accent">{formatScore(line.score.value)}</TrainingTag>
                      <span className={classes.engineMove}>
                        {line.sanMoves[0] ?? line.uciMoves[0]}
                      </span>
                    </div>
                  ))}
                </div>
              </>
            ) : (
              <span className={classes.muted}>
                {drill.finished
                  ? t("Gm.LineComplete", "Line complete.")
                  : t("Gm.BookMoves", {
                      count: drill.pool.length,
                      defaultValue_one: "{{count}} GM game follows this line",
                      defaultValue: "{{count}} GM games follow this line",
                    })}
              </span>
            )}

            <TrainingTag tone={drill.finished ? "neutral" : userTurn ? "success" : "neutral"}>
              {drill.finished
                ? t("Gm.LineComplete", "Line complete.")
                : userTurn
                  ? t("Gm.YourMove", "Your move.")
                  : t("Gm.OpponentMove", "Opponent move.")}
            </TrainingTag>
            {hint && <TrainingTag tone="accent">{hintSan ?? hint}</TrainingTag>}
            {!drill.finished && !drill.outOfBook && alternatives.length > 0 && (
              <div className={classes.engineLines}>
                {alternatives.map((option) => (
                  <div key={option.move} className={classes.engineLine}>
                    <TrainingTag tone="accent">{option.san}</TrainingTag>
                    <span className={classes.engineMove}>
                      {option.count}/{option.total}
                    </span>
                  </div>
                ))}
              </div>
            )}

            <TrainingActions>
              <TrainingButton
                icon={<IconBulb size={12} />}
                onClick={showHint}
                disabled={!drill || drill.outOfBook || !userTurn || Boolean(hint)}
              >
                {t("Gm.Hint", "Hint")}
              </TrainingButton>
              <TrainingButton
                variant="primary"
                icon={<IconRefresh size={12} />}
                onClick={() => beginDrill(pool, config.side)}
              >
                {t("Gm.NewDrill", "New drill")}
              </TrainingButton>
            </TrainingActions>
          </TrainingSection>

          <TrainingSection title={t("Gm.Record", "Record")}>
            <TrainingStats>
              <TrainingStat label={t("Gm.Played", "Drills")} value={record.games} />
              <TrainingStat label={t("Gm.Points", "Points")} value={record.points} />
              <TrainingStat label={t("Gm.HintRate", "Hint rate")} value={`${hintRate}%`} />
            </TrainingStats>
          </TrainingSection>
        </>
      ) : null}
    </TrainingTabLayout>
  );
}

/** Popup entry: opens the shared setup popup for GM training. */
export function GmTrainingWindow({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  return <TrainingSetupModal kind={opened ? "gm" : null} onClose={onClose} />;
}

export default GmTrainingWindow;
