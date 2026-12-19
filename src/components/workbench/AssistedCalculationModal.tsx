import { Badge, Button, Group, Modal, ScrollArea, Stack, Text } from "@mantine/core";
import { useAtomValue } from "jotai";
import { useEffect, useMemo, useState } from "react";
import type { BestMoves } from "@/bindings";
import { Chessground } from "@/chessground/Chessground";
import { activeTabAtom, engineMovesFamily, enginesAtom } from "@/state/atoms";
import { computeAssistedCalculation } from "@/utils/coach";

export function AssistedCalculationModal({
  opened,
  fen,
  engineKey,
  onClose,
}: {
  opened: boolean;
  fen: string;
  engineKey?: string;
  onClose: () => void;
}) {
  const [selectedSquare, setSelectedSquare] = useState<string | null>(null);
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);

  const primaryEngine = useMemo(
    () =>
      engines?.find((e) => e.type === "local" && e.loaded) ??
      engines?.find((e) => e.type === "local") ??
      null,
    [engines],
  );

  const engineMovesMap = useAtomValue(
    engineMovesFamily({
      tab: activeTab ?? "",
      engine: primaryEngine?.id ?? "",
    }),
  );

  const bestLines: BestMoves[] = useMemo(
    () => engineMovesMap.get(engineKey ?? `${fen}:`) ?? [],
    [engineMovesMap, engineKey, fen],
  );

  useEffect(() => {
    setSelectedSquare(null);
  }, [fen, opened]);

  const ratings = useMemo(
    () =>
      selectedSquare
        ? computeAssistedCalculation(fen, selectedSquare, bestLines)
        : [],
    [fen, selectedSquare, bestLines],
  );

  const autoShapes = useMemo(() => {
    const shapes: any[] = [];
    if (selectedSquare) {
      shapes.push({ orig: selectedSquare, brush: "blue" });
    }
    for (const r of ratings) {
      shapes.push({
        orig: r.dest,
        brush: r.rating,
      });
    }
    return shapes;
  }, [selectedSquare, ratings]);

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Group gap="xs">
          <Text fw={700} size="md">
            Assisted Calculation
          </Text>
          <Badge size="xs" variant="light">
            {bestLines.length > 0 ? "Engine-backed" : "Heuristic mode"}
          </Badge>
        </Group>
      }
      size={660}
      centered
      padding="lg"
    >
      <Stack gap="sm">
        <Group gap="xs">
          <Badge size="xs" color="green" variant="filled">
            Green = Strong
          </Badge>
          <Badge size="xs" color="yellow" variant="filled">
            Yellow = Playable
          </Badge>
          <Badge size="xs" color="red" variant="filled">
            Red = Risky / Blunder
          </Badge>
        </Group>

        <Text size="xs" c="dimmed">
          Click any piece (side to move) to highlight its legal target squares using traffic-light
          feedback without spoiling the full engine line.
        </Text>

        <Group align="flex-start" gap="lg" wrap="nowrap">
          <div
            style={{
              width: 320,
              height: 320,
              borderRadius: 6,
              overflow: "hidden",
              border: "1px solid var(--ui-border)",
              boxShadow: "var(--ui-shadow-board)",
              flex: "none",
            }}
          >
            <Chessground
              fen={fen}
              viewOnly={false}
              coordinates
              movable={{ free: false }}
              drawable={{
                enabled: false,
                visible: true,
                autoShapes,
              }}
              events={{
                select: (key) => setSelectedSquare(key),
              }}
            />
          </div>

          <Stack gap="xs" style={{ flex: 1, minWidth: 0 }}>
            <Text size="xs" fw={700}>
              {selectedSquare
                ? `Targets for piece on ${selectedSquare} (${ratings.length})`
                : "Select a piece on the board"}
            </Text>

            <ScrollArea h={268} offsetScrollbars scrollbarSize={6}>
              <Stack gap={4}>
                {ratings.map((r) => (
                  <Group
                    key={r.dest}
                    justify="space-between"
                    wrap="nowrap"
                    p={6}
                    style={{
                      borderRadius: 6,
                      border: "1px solid var(--ui-border)",
                      background: "var(--ui-surface)",
                    }}
                  >
                    <Group gap={6} wrap="nowrap">
                      <Badge size="xs" color={r.rating} variant="filled">
                        {r.san}
                      </Badge>
                    </Group>
                    <Text size="11px" c="dimmed" truncate>
                      {r.reason}
                    </Text>
                  </Group>
                ))}
                {selectedSquare && ratings.length === 0 && (
                  <Text size="xs" c="dimmed">
                    No legal moves for the square {selectedSquare}.
                  </Text>
                )}
              </Stack>
            </ScrollArea>
          </Stack>
        </Group>

        <Group justify="flex-end">
          <Button variant="default" size="sm" onClick={onClose}>
            Close
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
