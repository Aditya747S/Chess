import {
  Alert,
  Badge,
  Button,
  Group,
  Loader,
  Portal,
  ScrollArea,
  Stack,
  Text,
  UnstyledButton,
} from "@mantine/core";
import { IconAlertCircle, IconRefresh } from "@tabler/icons-react";
import { invoke } from "@tauri-apps/api/core";
import { isNormal } from "chessops";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { BestMoves, EngineOption, ScoreValue } from "@/bindings";
import { activeTabAtom, engineMovesFamily, enginesAtom } from "@/state/atoms";
import { coachShapeOverrideAtom, explainMovesOpenAtom } from "@/state/workbench";
import { positionFromFen } from "@/utils/chessops";
import {
  classifyMoveQuality,
  describeMove,
  listAllLegalMoves,
  type MoveQuality,
} from "@/utils/coach";
import { formatScore } from "@/utils/score";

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

const QUALITY_META: Record<MoveQuality, { label: string; color: string }> = {
  best: { label: "Best", color: "green" },
  sacrifice: { label: "Sacrifice", color: "teal" },
  good: { label: "Good", color: "blue" },
  inaccuracy: { label: "Inaccuracy", color: "yellow" },
  mistake: { label: "Mistake", color: "orange" },
  blunder: { label: "Blunder", color: "red" },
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
}: {
  fen: string;
  engineKey?: string;
}) {
  const [opened, setOpened] = useAtom(explainMovesOpenAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  const localEngine = useMemo(
    () =>
      engines?.find((e) => e.type === "local" && e.loaded) ??
      engines?.find((e) => e.type === "local") ??
      null,
    [engines],
  );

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
    const reqId = ++requestIdRef.current;
    setLoading(true);
    setError(null);
    setResult(null);
    try {
      const options: EngineOption[] = (localEngine.settings ?? [])
        .filter((s) => s.name !== "MultiPV")
        .map((s) => ({
          name: s.name,
          value: s.value?.toString() ?? "",
        }));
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
  }, [fen, localEngine]);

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

  const [pos] = useMemo(() => positionFromFen(fen), [fen]);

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
        const legal = listAllLegalMoves(pos).find(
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
        const legal = listAllLegalMoves(pos).find(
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
    const legalMoves = listAllLegalMoves(pos);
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
      <aside
        aria-label="Explain All Moves"
        style={{
          width: "100%",
          height: "100%",
          minHeight: 0,
          display: "flex",
          flexDirection: "column",
          background: "var(--ui-surface)",
          overflow: "hidden",
        }}
      >
        {/* Status strip inside the resizable/snappable Mosaic window */}
        <div
          style={{
            flexShrink: 0,
            padding: "6px 10px",
            borderBottom: "1px solid var(--ui-border-subtle)",
            background: "var(--ui-surface-subtle)",
          }}
        >
          <Group justify="space-between" wrap="nowrap" gap="xs">
            <Badge
              size="xs"
              variant="filled"
              color={sideToMove === "White" ? "gray" : "dark"}
              style={{ flexShrink: 0 }}
            >
              {sideToMove} to move
            </Badge>
            {result ? (
              <Text size="10px" c="dimmed" truncate>
                d{result.depth} · {result.analyzedCount}/{result.totalLegalMoves} moves (
                {localEngine?.name ?? "engine"})
              </Text>
            ) : (
              <Text size="10px" c="dimmed" truncate>
                Live candidate analysis
              </Text>
            )}
          </Group>
        </div>

        {/* Filter Chips */}
        {!loading && hasEngineData && (
          <Group
            gap={4}
            wrap="wrap"
            px={10}
            py={6}
            style={{
              flexShrink: 0,
              borderBottom: "1px solid var(--ui-border-subtle)",
            }}
          >
            <Button
              size="compact-xs"
              variant={filterQuality === "all" ? "filled" : "light"}
              onClick={() => setFilterQuality("all")}
            >
              All ({rows.length})
            </Button>
            {GROUP_ORDER.filter((q) => rows.some((r) => r.quality === q)).map((q) => (
              <Button
                key={q}
                size="compact-xs"
                color={QUALITY_META[q].color}
                variant={filterQuality === q ? "filled" : "light"}
                onClick={() => setFilterQuality(q)}
              >
                {QUALITY_META[q].label} ({rows.filter((r) => r.quality === q).length})
              </Button>
            ))}
          </Group>
        )}

        {/* Scrollable Content */}
        <ScrollArea style={{ flex: 1, minHeight: 0 }} offsetScrollbars scrollbarSize={6}>
          <Stack gap="xs" p={10}>
            {loading && (
              <Group justify="center" py="lg" gap="xs">
                <Loader size="sm" />
                <Text size="xs" c="dimmed">
                  Analyzing {sideToMove}&apos;s moves with {localEngine?.name ?? "engine"}…
                </Text>
              </Group>
            )}

            {error && (
              <Alert color="red" icon={<IconAlertCircle size={15} />} title="Analysis failed">
                {error}
              </Alert>
            )}

            {!loading && !hasEngineData && (
              <Alert
                color="blue"
                variant="light"
                icon={<IconAlertCircle size={15} />}
                title={`No engine loaded (${sideToMove} to move)`}
              >
                Showing real tactical &amp; positional tags for {sideToMove}&apos;s moves. Load a
                local UCI engine in the desktop app for scored MultiPV explanations.
              </Alert>
            )}

            {!loading &&
              activeRows.length > 0 &&
              grouped.map(({ quality, items }) => {
                const meta = QUALITY_META[quality];
                return (
                  <Stack key={quality} gap={4}>
                    <Group gap="xs">
                      <Badge size="xs" color={meta.color} variant="filled">
                        {meta.label}
                      </Badge>
                      <Text size="xs" c="dimmed">
                        {items.length}
                      </Text>
                    </Group>
                    {items.map((row) => (
                      <UnstyledButton
                        key={row.uci}
                        onMouseEnter={() => previewArrow(row)}
                        onMouseLeave={() => previewArrow(null)}
                        onClick={() => previewArrow(row)}
                        style={{
                          width: "100%",
                          padding: "6px 8px",
                          borderRadius: 6,
                          border:
                            hoveredUci === row.uci
                              ? "1px solid var(--ui-accent-border)"
                              : "1px solid var(--ui-border)",
                          background:
                            hoveredUci === row.uci
                              ? "var(--ui-accent-soft)"
                              : "var(--ui-surface)",
                        }}
                      >
                        <Group justify="space-between" wrap="nowrap" gap={6}>
                          <Group gap={5} wrap="nowrap">
                            <Text size="xs" fw={700} ff="monospace">
                              {row.san}
                            </Text>
                            <Badge size="xs" variant="light" color={meta.color}>
                              {row.scoreText}
                            </Badge>
                            {row.depth > 0 && (
                              <Text size="10px" c="dimmed">
                                d{row.depth}
                              </Text>
                            )}
                          </Group>
                        </Group>
                        <Text size="11px" c="dimmed" mt={2} lh={1.3}>
                          {row.reason}
                        </Text>
                        {row.tags.length > 0 && (
                          <Group gap={3} mt={3}>
                            {row.tags.map((tag) => (
                              <Badge
                                key={tag}
                                size="xs"
                                variant="outline"
                                color={
                                  tag === "hanging"
                                    ? "red"
                                    : tag === "checkmate" || tag === "fork"
                                      ? "teal"
                                      : "gray"
                                }
                              >
                                {tag}
                              </Badge>
                            ))}
                          </Group>
                        )}
                        {row.pv && (
                          <Text size="10px" c="dimmed" ff="monospace" mt={2} truncate>
                            PV: {row.pv}
                          </Text>
                        )}
                      </UnstyledButton>
                    ))}
                  </Stack>
                );
              })}
          </Stack>
        </ScrollArea>

        {/* Pinned Footer */}
        <Group
          justify="space-between"
          px={10}
          py={6}
          style={{
            flexShrink: 0,
            borderTop: "1px solid var(--ui-border-subtle)",
            background: "var(--ui-chrome)",
          }}
        >
          <Button
            size="compact-xs"
            variant="light"
            leftSection={<IconRefresh size={12} />}
            loading={loading}
            disabled={!IS_TAURI || !localEngine}
            onClick={() => void runAnalysis()}
          >
            Re-analyze
          </Button>
          <Text size="10px" c="dimmed">
            Auto-updates on every move
          </Text>
        </Group>
      </aside>
    </Portal>
  );
}
