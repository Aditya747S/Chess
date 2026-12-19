import { ActionIcon, Badge, Button, Group, Modal, Stack, Text, Tooltip } from "@mantine/core";
import { IconArrowBackUp, IconArrowsExchange, IconRefresh } from "@tabler/icons-react";
import { Chess } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { makeFen } from "chessops/fen";
import { useEffect, useMemo, useState } from "react";
import { Chessground } from "@/chessground/Chessground";
import { positionFromFen } from "@/utils/chessops";

export function AnalysisBoardModal({
  opened,
  mainFen,
  onClose,
}: {
  opened: boolean;
  mainFen: string;
  onClose: () => void;
}) {
  const [history, setHistory] = useState<string[]>([mainFen]);
  const [orientation, setOrientation] = useState<"white" | "black">("white");

  useEffect(() => {
    if (opened) {
      setHistory([mainFen]);
    }
  }, [opened, mainFen]);

  const currentFen = history[history.length - 1] ?? mainFen;
  const [pos] = useMemo(() => positionFromFen(currentFen), [currentFen]);
  const dests = useMemo(() => (pos ? chessgroundDests(pos) : undefined), [pos]);

  const handleMove = (orig: string, dest: string) => {
    if (!pos) return;
    const from = (orig.charCodeAt(1) - 49) * 8 + (orig.charCodeAt(0) - 97);
    const to = (dest.charCodeAt(1) - 49) * 8 + (dest.charCodeAt(0) - 97);
    const moving = pos.board.get(from);
    const toRank = Math.floor(to / 8);
    const promotion =
      moving?.role === "pawn" && (toRank === 0 || toRank === 7)
        ? ("queen" as const)
        : undefined;
    const mv = promotion ? { from, to, promotion } : { from, to };
    if (!pos.isLegal(mv)) return;
    const next = pos.clone();
    next.play(mv);
    setHistory((prev) => [...prev, makeFen(next.toSetup())]);
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Group gap="xs">
          <Text fw={700} size="md">
            Analysis Board (Scratchpad)
          </Text>
          <Badge size="xs" variant="light">
            {history.length - 1} moves
          </Badge>
        </Group>
      }
      size={460}
      centered
      padding="md"
    >
      <Stack gap="sm">
        <Text size="xs" c="dimmed">
          Experiment freely with variations here — your main game notation is never modified.
        </Text>

        <div
          style={{
            width: "100%",
            aspectRatio: "1",
            borderRadius: 6,
            overflow: "hidden",
            border: "1px solid var(--ui-border)",
            boxShadow: "var(--ui-shadow-board)",
          }}
        >
          <Chessground
            fen={currentFen}
            orientation={orientation}
            coordinates
            turnColor={pos?.turn ?? "white"}
            movable={{
              free: false,
              color: pos?.turn ?? "white",
              dests,
              events: {
                after: handleMove,
              },
            }}
          />
        </div>

        <Group justify="space-between">
          <Group gap="xs">
            <Tooltip label="Undo move">
              <ActionIcon
                variant="default"
                size="md"
                disabled={history.length <= 1}
                onClick={() => setHistory((prev) => (prev.length > 1 ? prev.slice(0, -1) : prev))}
                aria-label="Undo move"
              >
                <IconArrowBackUp size={16} />
              </ActionIcon>
            </Tooltip>
            <Tooltip label="Flip board">
              <ActionIcon
                variant="default"
                size="md"
                onClick={() => setOrientation((o) => (o === "white" ? "black" : "white"))}
                aria-label="Flip board"
              >
                <IconArrowsExchange size={16} />
              </ActionIcon>
            </Tooltip>
            <Button
              size="xs"
              variant="light"
              leftSection={<IconRefresh size={13} />}
              onClick={() => setHistory([mainFen])}
            >
              Sync Main Board
            </Button>
          </Group>
          <Button
            size="xs"
            variant="default"
            onClick={() => setHistory([makeFen(Chess.default().toSetup())])}
          >
            Start Pos
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
