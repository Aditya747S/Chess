import { Box, Group, Text, useMantineTheme } from "@mantine/core";
import { ScatterChart, Scatter, XAxis, YAxis, ZAxis, CartesianGrid, ReferenceLine, Tooltip, ResponsiveContainer } from "recharts";
import { makeUci } from "chessops";
import { useAtomValue } from "jotai";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { BestMoves } from "@/bindings";
import { activeTabAtom, engineMovesFamily } from "@/state/atoms";
import { uciNormalize } from "@/utils/chess";
import { positionFromFen } from "@/utils/chessops";
import type { Engine } from "@/utils/engines";
import { normalizeScore } from "@/utils/score";
import type { TreeNode } from "@/utils/treeReducer";

type PositionPoint = { ply: number; move: string; fen: string; moves: string[] };
type EvalPoint = PositionPoint & { score: number; scoreText: string };

export function evalPoint(
  point: PositionPoint,
  best: BestMoves | undefined,
): EvalPoint | undefined {
  if (!best) return undefined;
  // Engine scores are already from White's point of view; normalizeScore with
  // "white" only clamps centipawns and maps mate distances to the axis limit.
  const whiteScore = normalizeScore(best.score.value, "white");
  return {
    ...point,
    score: whiteScore / 100,
    scoreText:
      best.score.value.type === "mate"
        ? `${whiteScore >= 0 ? "+" : "-"}M${Math.abs(best.score.value.value)}`
        : `${(whiteScore / 100).toFixed(2)}`,
  };
}

export function mainlinePositions(root: TreeNode, variant?: string | null): PositionPoint[] {
  const result: PositionPoint[] = [];
  const moves: string[] = [];
  let node: TreeNode | undefined = root;
  let ply = 0;
  const [position] = positionFromFen(root.fen, variant);
  while (node) {
    if (node.move) {
      // Engine results are keyed by normalized UCI (castling as king-takes-rook),
      // so the chart has to build the same keys.
      moves.push(position ? uciNormalize(position, node.move) : makeUci(node.move));
      position?.play(node.move);
      ply += 1;
      result.push({ ply, move: node.san ?? "", fen: node.fen, moves: [...moves] });
    }
    node = node.children[0];
  }
  return result;
}

function EngineSeries({ engine, positions, rootFen, color }: {
  engine: Engine;
  positions: PositionPoint[];
  rootFen: string;
  color: string;
}) {
  const tab = useAtomValue(activeTabAtom);
  const evals = useAtomValue(engineMovesFamily({ engine: engine.id, tab: tab ?? "" }));
  const data = useMemo(() => positions.flatMap((point) => {
    const mapped = evalPoint(point, evals.get(`${rootFen}:${point.moves.join(",")}`)?.[0]);
    return mapped ? [mapped] : [];
  }), [evals, positions, rootFen]);

  if (!tab) return null;
  return <Scatter name={engine.name} data={data} fill={color} isAnimationActive={false} />;
}

export function EvalHistoryChart({ root, engines, variant }: { root: TreeNode; engines: Engine[]; variant?: string | null }) {
  const { t } = useTranslation();
  const theme = useMantineTheme();
  const positions = useMemo(() => mainlinePositions(root, variant), [root, variant]);
  const loadedEngines = engines.filter((engine) => engine.loaded).slice(0, 4);
  const seriesColors = [theme.colors.blue[6], theme.colors.orange[6], theme.colors.teal[6], theme.colors.grape[6]];

  return (
    <Box h="100%" w="100%" p="sm" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <Group justify="space-between" align="center">
        <Text fw={700} size="sm">{t("Board.EvaluationByMove")}</Text>
        <Text c="dimmed" size="xs">{t("Board.WhiteAdvantagePawns")}</Text>
      </Group>
      {loadedEngines.length === 0 ? (
        <Box flex={1} style={{ display: "grid", placeItems: "center" }}>
          <Text c="dimmed" size="sm" ta="center" maw={360}>
            {t("Board.NoEngineEvaluations")}
          </Text>
        </Box>
      ) : (
        <Box style={{ flex: 1, minHeight: 160, width: "100%" }}>
          <ResponsiveContainer width="100%" height="100%">
            <ScatterChart margin={{ top: 10, right: 12, bottom: 8, left: 0 }}>
              <CartesianGrid stroke={theme.colors.dark[3]} strokeDasharray="3 3" />
              <XAxis type="number" dataKey="ply" name="Ply" domain={[0, "dataMax"]} tick={{ fill: theme.colors.gray[6], fontSize: 11 }} />
              <YAxis type="number" dataKey="score" name="Eval" domain={[-10, 10]} tick={{ fill: theme.colors.gray[6], fontSize: 11 }} tickFormatter={(value: number) => `${value > 0 ? "+" : ""}${value}`} />
              <ZAxis range={[48, 48]} />
              <ReferenceLine y={0} stroke={theme.colors.gray[6]} strokeDasharray="4 4" />
              <Tooltip content={({ active, payload }) => {
                const point = payload?.[0]?.payload as EvalPoint | undefined;
                if (!active || !point) return null;
                return <Box p="xs" style={{ background: theme.white, border: `1px solid ${theme.colors.gray[4]}`, borderRadius: 6 }}>
                  <Text size="xs" fw={600}>{Math.ceil(point.ply / 2)}{point.ply % 2 ? "." : "..."} {point.move}</Text>
                  <Text size="xs">{payload?.[0]?.name}: {point.scoreText}</Text>
                </Box>;
              }} />
              {loadedEngines.map((engine, index) => (
                <EngineSeries key={engine.id} engine={engine} positions={positions} rootFen={root.fen} color={seriesColors[index]} />
              ))}
            </ScatterChart>
          </ResponsiveContainer>
        </Box>
      )}
    </Box>
  );
}
