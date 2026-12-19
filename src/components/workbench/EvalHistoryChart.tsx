import { Box, Group, Text, useMantineTheme } from "@mantine/core";
import { ScatterChart, Scatter, XAxis, YAxis, ZAxis, CartesianGrid, ReferenceLine, Tooltip, ResponsiveContainer } from "recharts";
import { makeUci } from "chessops";
import { useAtomValue } from "jotai";
import { useMemo } from "react";
import { activeTabAtom, engineMovesFamily } from "@/state/atoms";
import type { Engine } from "@/utils/engines";
import { normalizeScore } from "@/utils/score";
import { positionFromFen } from "@/utils/chessops";
import type { TreeNode } from "@/utils/treeReducer";

type PositionPoint = { ply: number; move: string; fen: string; moves: string[] };
type EvalPoint = PositionPoint & { score: number; scoreText: string };

function mainlinePositions(root: TreeNode): PositionPoint[] {
  const result: PositionPoint[] = [];
  const moves: string[] = [];
  let node: TreeNode | undefined = root;
  let ply = 0;
  while (node) {
    if (node.move) {
      moves.push(makeUci(node.move));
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
    const best = evals.get(`${rootFen}:${point.moves.join(",")}`)?.[0];
    if (!best) return [];
    const [position] = positionFromFen(point.fen);
    if (!position) return [];
    const whiteScore = normalizeScore(best.score.value, position.turn);
    return [{ ...point, score: Math.max(-1000, Math.min(1000, whiteScore)) / 100, scoreText: best.score.value.type === "mate" ? `${whiteScore >= 0 ? "+" : "-"}M${Math.abs(best.score.value.value)}` : `${(whiteScore / 100).toFixed(2)}` }];
  }), [evals, positions, rootFen]);

  if (!tab) return null;
  return <Scatter name={engine.name} data={data} fill={color} isAnimationActive={false} />;
}

export function EvalHistoryChart({ root, engines }: { root: TreeNode; engines: Engine[] }) {
  const theme = useMantineTheme();
  const positions = useMemo(() => mainlinePositions(root), [root]);
  const loadedEngines = engines.filter((engine) => engine.loaded).slice(0, 4);
  const seriesColors = [theme.colors.blue[6], theme.colors.orange[6], theme.colors.teal[6], theme.colors.grape[6]];

  return (
    <Box h="100%" w="100%" p="sm" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <Group justify="space-between" align="center">
        <Text fw={700} size="sm">Evaluation by move</Text>
        <Text c="dimmed" size="xs">White advantage · pawns</Text>
      </Group>
      {loadedEngines.length === 0 ? (
        <Box flex={1} style={{ display: "grid", placeItems: "center" }}>
          <Text c="dimmed" size="sm" ta="center" maw={360}>
            No engine evaluations are available for these moves. This chart fills as an engine analyzes positions.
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
