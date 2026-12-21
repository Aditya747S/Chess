import { Button, Group, ScrollArea, SegmentedControl } from "@mantine/core";
import { IconArrowLeft, IconArrowRight } from "@tabler/icons-react";
import { useNavigate } from "@tanstack/react-router";
import { Chess } from "chessops/chess";
import { INITIAL_FEN, makeFen, parseFen } from "chessops/fen";
import { parseSan } from "chessops/san";
import { useAtom, useSetAtom, useStore } from "jotai";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import useSWRImmutable from "swr/immutable";
import { commands, type PositionStats } from "@/bindings";
import {
  activeTabAtom,
  currentDbTabAtom,
  currentDbTypeAtom,
  currentLocalOptionsAtom,
  storedReferenceDbAtom,
  tabFamily,
  tabsAtom,
} from "@/state/atoms";
import { createTab } from "@/utils/tabs";
import classes from "./OpeningsPanel.module.css";
import ResultsChart from "./ResultsChart";

export interface OpeningSource {
  file: string;
  player: string;
}

interface MoveEntry {
  move: string;
  total: number;
  white: number;
  draw: number;
  black: number;
  nextFen: string;
  openingName: string;
}

function applyMoveToFen(fen: string, san: string): string | null {
  const setup = parseFen(fen);
  if (setup.isErr) return null;
  const pos = Chess.fromSetup(setup.value);
  if (pos.isErr) return null;
  const move = parseSan(pos.value, san);
  if (!move) return null;
  pos.value.play(move);
  return makeFen(pos.value.toSetup());
}

function formatMoveLabel(san: string, plyIndex: number): string {
  const moveNumber = Math.floor(plyIndex / 2) + 1;
  return plyIndex % 2 === 0 ? `${moveNumber}. ${san}` : `${moveNumber}... ${san}`;
}

async function fetchOpeningsForPosition({
  sources,
  playerName,
  color,
  fen,
}: {
  sources: OpeningSource[];
  playerName: string;
  color: "white" | "black";
  fen: string;
}): Promise<{ entries: MoveEntry[]; totalGames: number; currentOpening: string }> {
  const aggregated = new Map<string, PositionStats>();

  const responses = await Promise.all(
    sources.map(async (source) => {
      const player = source.player || playerName;
      const res = await commands.searchPosition(
        source.file,
        {
          position: { fen, type_: "exact" },
          player1: color === "white" ? player : null,
          player2: color === "black" ? player : null,
          options: {
            skipCount: true,
            page: 1,
            pageSize: 1,
            sort: "date",
            direction: "desc",
          },
        },
        `account-openings-${color}`,
      );
      if (res.status === "ok") {
        return res.data[0];
      }
      return [];
    }),
  );

  for (const list of responses) {
    for (const stat of list) {
      if (!stat.move || stat.move === "*") continue;
      const existing = aggregated.get(stat.move);
      if (existing) {
        existing.total += stat.total;
        existing.white += stat.white;
        existing.draw += stat.draw;
        existing.black += stat.black;
      } else {
        aggregated.set(stat.move, { ...stat });
      }
    }
  }

  const sorted = Array.from(aggregated.values()).sort((a, b) => b.total - a.total);
  const totalGames = sorted.reduce((acc, s) => acc + s.total, 0);

  let currentOpening = "";
  if (fen !== INITIAL_FEN) {
    const openingRes = await commands.getOpeningFromFen(fen);
    if (openingRes.status === "ok") {
      currentOpening = openingRes.data;
    }
  }

  const entries = await Promise.all(
    sorted.slice(0, 20).map(async (stat) => {
      const nextFen = applyMoveToFen(fen, stat.move) ?? "";
      let openingName = "";
      if (nextFen) {
        const res = await commands.getOpeningFromFen(nextFen);
        if (res.status === "ok") {
          openingName = res.data;
        }
      }
      return {
        ...stat,
        nextFen,
        openingName,
      };
    }),
  );

  return { entries, totalGames, currentOpening };
}

function OpeningsPanel({
  playerName,
  openingSources,
}: {
  playerName: string;
  openingSources?: OpeningSource[];
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const store = useStore();
  const [, setTabs] = useAtom(tabsAtom);
  const [, setActiveTab] = useAtom(activeTabAtom);
  const setReferenceDatabase = useSetAtom(storedReferenceDbAtom);
  const [color, setColor] = useState<"white" | "black">("white");
  const [history, setHistory] = useState<{ san: string; fen: string }[]>([]);
  const sources = openingSources ?? [];

  const currentFen = history.length > 0 ? history[history.length - 1].fen : INITIAL_FEN;
  const sourceKey = useMemo(
    () => sources.map((s) => `${s.file}::${s.player}`).join("|"),
    [sources],
  );

  const { data, isLoading, error } = useSWRImmutable(
    sources.length > 0
      ? ["account-openings", sourceKey, playerName, color, currentFen]
      : null,
    () =>
      fetchOpeningsForPosition({
        sources,
        playerName,
        color,
        fen: currentFen,
      }),
    { shouldRetryOnError: false },
  );

  const handleColorChange = (next: "white" | "black") => {
    setColor(next);
    setHistory([]);
  };

  const handleDrillIn = (entry: MoveEntry) => {
    if (!entry.nextFen) return;
    setHistory((prev) => [...prev, { san: entry.move, fen: entry.nextFen }]);
  };

  const handleJumpTo = (index: number) => {
    if (index < 0) {
      setHistory([]);
      return;
    }
    setHistory((prev) => prev.slice(0, index + 1));
  };

  const openDatabaseInTabs = async () => {
    const source = sources.find((s) => s.player === playerName) ?? sources[0];
    const player = source?.player || playerName;

    if (source) {
      setReferenceDatabase(source.file);
    }

    const tabId = await createTab({
      tab: {
        name: t("OpeningsPanel.DatabaseTabName", {
          player: playerName,
          color: color === "white" ? t("Fen.White") : t("Fen.Black"),
        }),
        type: "analysis",
      },
      setTabs,
      setActiveTab,
    });

    store.set(activeTabAtom, tabId);
    store.set(tabFamily(tabId), "database");
    store.set(currentDbTypeAtom, "local");
    store.set(currentDbTabAtom, "stats");
    store.set(currentLocalOptionsAtom, (prev) => ({
      ...prev,
      position: { fen: currentFen, type_: "exact" },
      player1: color === "white" ? player : undefined,
      player2: color === "black" ? player : undefined,
      outcome: undefined,
    }));

    void navigate({ to: "/" });
  };

  const entries = data?.entries ?? [];
  const totalGames = data?.totalGames ?? 0;

  return (
    <div className={classes.panel}>
      <div className={classes.toolbar}>
        <div className={classes.toolbarRow}>
          <SegmentedControl
            size="xs"
            value={color}
            onChange={(value) => handleColorChange(value as "white" | "black")}
            data={[
              {
                value: "white",
                label: (
                  <Group gap={6} justify="center" wrap="nowrap">
                    <span className={classes.whitePiece} aria-hidden="true" />
                    {t("Home.Personal.AsWhite")}
                  </Group>
                ),
              },
              {
                value: "black",
                label: (
                  <Group gap={6} justify="center" wrap="nowrap">
                    <span className={classes.blackPiece} aria-hidden="true" />
                    {t("Home.Personal.AsBlack")}
                  </Group>
                ),
              },
            ]}
          />
          <Button
            size="compact-xs"
            variant="subtle"
            rightSection={<IconArrowRight size={13} aria-hidden="true" />}
            onClick={openDatabaseInTabs}
          >
            {t("Home.Personal.OpenInAnalysis")}
          </Button>
        </div>

        <div className={classes.toolbarRow}>
          <div className={classes.breadcrumb} aria-label={t("OpeningsPanel.OpeningLine")}>
            <button
              type="button"
              className={`${classes.crumbBtn} ${
                history.length === 0 ? classes.crumbBtnActive : ""
              }`}
              onClick={() => handleJumpTo(-1)}
            >
              {t("OpeningsPanel.Start")}
            </button>
            {history.map((step, idx) => (
              <span key={`${step.san}-${idx}`} style={{ display: "inline-flex", alignItems: "center" }}>
                <span className={classes.crumbSep}>/</span>
                <button
                  type="button"
                  className={`${classes.crumbBtn} ${
                    idx === history.length - 1 ? classes.crumbBtnActive : ""
                  }`}
                  onClick={() => handleJumpTo(idx)}
                >
                  {formatMoveLabel(step.san, idx)}
                </button>
              </span>
            ))}
          </div>
          {totalGames > 0 && (
            <span className={classes.summaryText}>
              {t("OpeningsPanel.GameCount", {
                count: totalGames,
                games: totalGames.toLocaleString(),
              })}
            </span>
          )}
        </div>

        {data?.currentOpening && (
          <div className={classes.toolbarRow}>
            <span className={classes.openingTitle}>{data.currentOpening}</span>
            {history.length > 0 && (
              <Button
                size="compact-xs"
                variant="subtle"
                leftSection={<IconArrowLeft size={12} aria-hidden="true" />}
                onClick={() => handleJumpTo(history.length - 2)}
              >
                {t("OpeningsPanel.Back")}
              </Button>
            )}
          </div>
        )}
      </div>

      <ScrollArea className={classes.scrollArea} type="auto" offsetScrollbars="y" scrollbarSize={6}>
        {sources.length === 0 && (
          <div className={classes.emptyState}>{t("OpeningsPanel.NoDatabase")}</div>
        )}

        {sources.length > 0 && isLoading && (
          <div className={classes.list} aria-busy="true">
            {[0, 1, 2, 3, 4].map((idx) => (
              <div key={idx} className={classes.skeletonRow}>
                <div className={classes.toolbarRow}>
                  <div className={classes.skeletonBar} style={{ width: `${38 - idx * 3}%` }} />
                  <div className={classes.skeletonBar} style={{ width: "16%" }} />
                </div>
                <div className={classes.skeletonBar} style={{ width: "100%", height: 6 }} />
              </div>
            ))}
          </div>
        )}

        {sources.length > 0 && !isLoading && error && (
          <div className={classes.emptyState}>
            {error instanceof Error ? error.message : String(error)}
          </div>
        )}

        {sources.length > 0 && !isLoading && !error && entries.length === 0 && (
          <div className={classes.emptyState}>
            {t("OpeningsPanel.NoMoves", {
              player: playerName,
              color: color === "white" ? t("Fen.White") : t("Fen.Black"),
            })}
          </div>
        )}

        {sources.length > 0 && !isLoading && !error && entries.length > 0 && (
          <div className={classes.list}>
            {entries.map((entry) => {
              const won = color === "white" ? entry.white : entry.black;
              const lost = color === "white" ? entry.black : entry.white;
              const draw = entry.total - won - lost;
              const pct = totalGames > 0 ? Math.round((entry.total / totalGames) * 100) : 0;
              const winPct = entry.total > 0 ? Math.round((won / entry.total) * 100) : 0;
              const drawPct = entry.total > 0 ? Math.round((draw / entry.total) * 100) : 0;
              const lossPct = Math.max(0, 100 - winPct - drawPct);

              return (
                <button
                  key={entry.move}
                  type="button"
                  className={classes.row}
                  onClick={() => handleDrillIn(entry)}
                >
                  <div className={classes.rowTop}>
                    <div className={classes.moveInfo}>
                      <span className={classes.moveSan}>
                        {formatMoveLabel(entry.move, history.length)}
                      </span>
                      {entry.openingName && (
                        <span className={classes.openingName}>{entry.openingName}</span>
                      )}
                    </div>
                    <div className={classes.statsRight}>
                      <span className={classes.gameCount}>{entry.total.toLocaleString()}</span>
                      <span className={classes.sharePct}>{pct}%</span>
                    </div>
                  </div>
                  <div className={classes.wdlMeta}>
                    <div className={classes.wdlBar}>
                      <ResultsChart won={won} draw={draw} lost={lost} size="sm" />
                    </div>
                    <span>
                      {winPct}% / {drawPct}% / {lossPct}%
                    </span>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </ScrollArea>
    </div>
  );
}

export default OpeningsPanel;
