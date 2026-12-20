import {
  Badge,
  Button,
  Checkbox,
  Group,
  Modal,
  ScrollArea,
  Stack,
  Text,
  TextInput,
  Tooltip,
  UnstyledButton,
} from "@mantine/core";
import { IconSearch } from "@tabler/icons-react";
import { Chess } from "chessops";
import { makeFen } from "chessops/fen";
import { parseSan } from "chessops/san";
import { useMemo, useState } from "react";
import { Chessground } from "@/chessground/Chessground";
import openingTrainingData from "@/data/openingTraining.json";

export type OpeningTrainingEntry = {
  id: number;
  family: string;
  variation: string;
  displayName: string;
  eco: string;
  pgn: string;
  isDetailed: boolean;
};

const ALL_ENTRIES = openingTrainingData as OpeningTrainingEntry[];

function computePosition(pgn: string): { fen: string; sans: string[] } {
  const pos = Chess.default();
  const sans: string[] = [];
  const tokens = pgn.split(/\s+/).filter((t) => t && !/^\d+\.+$/.test(t));
  for (const tok of tokens) {
    const move = parseSan(pos, tok);
    if (!move) break;
    pos.play(move);
    sans.push(tok);
  }
  return { fen: makeFen(pos.toSetup()), sans };
}

export function OpeningTrainingModal({
  opened,
  onClose,
  onStart,
}: {
  opened: boolean;
  onClose: () => void;
  onStart: (opts: {
    entry: OpeningTrainingEntry;
    learnMoves: boolean;
    changeSides: boolean;
    detailed: boolean;
    sans: string[];
  }) => void;
}) {
  const [learnMoves, setLearnMoves] = useState(false);
  const [changeSides, setChangeSides] = useState(false);
  const [detailed, setDetailed] = useState(false);
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<number>(ALL_ENTRIES[0]?.id ?? 1);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return ALL_ENTRIES.filter((item) => {
      if (!detailed && item.isDetailed) return false;
      if (!q) return true;
      return (
        item.displayName.toLowerCase().includes(q) ||
        item.eco.toLowerCase().includes(q) ||
        item.pgn.toLowerCase().includes(q)
      );
    });
  }, [detailed, query]);

  const selected = filtered.find((item) => item.id === selectedId) ?? filtered[0];

  const { fen, sans } = useMemo(
    () => (selected ? computePosition(selected.pgn) : { fen: makeFen(Chess.default().toSetup()), sans: [] as string[] }),
    [selected],
  );

  const handleConfirm = () => {
    if (!selected) return;
    onStart({
      entry: selected,
      learnMoves,
      changeSides,
      detailed,
      sans,
    });
    onClose();
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={700} size="md">
          Opening training
        </Text>
      }
      size={760}
      centered
      padding="lg"
    >
      <Stack gap="md">
        {/* Clean single-row toggle bar for the 3 training options */}
        <Group
          gap="xl"
          px="md"
          py={10}
          style={{
            border: "1px solid var(--ui-border)",
            borderRadius: 8,
            background: "var(--ui-surface-subtle)",
          }}
        >
          <Tooltip
            label="Play the entire opening line from move 1; the coach interrupts on off-book moves"
            openDelay={250}
            position="bottom"
          >
            <div>
              <Checkbox
                size="sm"
                label="Learn moves"
                checked={learnMoves}
                onChange={(e) => setLearnMoves(e.currentTarget.checked)}
              />
            </div>
          </Tooltip>
          <Tooltip
            label="Automatically alternate between White and Black on each new training round"
            openDelay={250}
            position="bottom"
          >
            <div>
              <Checkbox
                size="sm"
                label="Change sides"
                checked={changeSides}
                onChange={(e) => setChangeSides(e.currentTarget.checked)}
              />
            </div>
          </Tooltip>
          <Tooltip
            label="Include all 111 sub-variations alongside the 39 main openings"
            openDelay={250}
            position="bottom"
          >
            <div>
              <Checkbox
                size="sm"
                label="Detailed"
                checked={detailed}
                onChange={(e) => setDetailed(e.currentTarget.checked)}
              />
            </div>
          </Tooltip>
        </Group>

        {/* Spacious split panel: searchable opening list left, live board preview right */}
        <Group align="stretch" gap="lg" wrap="nowrap">
          <Stack gap="xs" style={{ flex: 1, minWidth: 0 }}>
            <TextInput
              size="sm"
              leftSection={<IconSearch size={15} />}
              placeholder={`Search ${detailed ? "150" : "39"} openings (name, ECO, or moves)…`}
              value={query}
              onChange={(e) => setQuery(e.currentTarget.value)}
            />
            <div
              style={{
                flex: 1,
                minHeight: 332,
                border: "1px solid var(--ui-border)",
                borderRadius: 8,
                background: "var(--ui-surface)",
                overflow: "hidden",
              }}
            >
              <ScrollArea h={332} offsetScrollbars scrollbarSize={7}>
                <Stack gap={2} p={6}>
                  {filtered.map((item) => {
                    const isSelected = selected?.id === item.id;
                    return (
                      <UnstyledButton
                        key={item.id}
                        onClick={() => setSelectedId(item.id)}
                        onDoubleClick={handleConfirm}
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 10,
                          width: "100%",
                          padding: "8px 12px",
                          borderRadius: 6,
                          fontSize: 13.5,
                          fontWeight: isSelected ? 600 : 400,
                          background: isSelected ? "var(--ui-accent)" : "transparent",
                          color: isSelected ? "#ffffff" : "var(--ui-ink)",
                        }}
                      >
                        <span
                          style={{
                            minWidth: 0,
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                        >
                          {detailed ? item.displayName : item.family}
                        </span>
                        <span
                          style={{
                            fontSize: 11.5,
                            opacity: isSelected ? 0.92 : 0.62,
                            flex: "none",
                            fontFamily: "var(--ui-mono)",
                          }}
                        >
                          {item.eco}
                        </span>
                      </UnstyledButton>
                    );
                  })}
                  {filtered.length === 0 && (
                    <Text size="sm" c="dimmed" ta="center" py="xl">
                      No matching openings found.
                    </Text>
                  )}
                </Stack>
              </ScrollArea>
            </div>
          </Stack>

          <Stack gap="sm" w={272} style={{ flex: "none" }}>
            {selected && (
              <>
                <div
                  style={{
                    width: 272,
                    height: 272,
                    borderRadius: 6,
                    overflow: "hidden",
                    border: "1px solid var(--ui-border)",
                    boxShadow: "var(--ui-shadow-board)",
                    background: "var(--ui-surface)",
                    // 3D piece sprites stand above the board; anchor at the bottom so they fit.
                    display: "flex",
                    alignItems: "flex-end",
                  }}
                >
                  <Chessground
                    fen={fen}
                    orientation={changeSides ? "black" : "white"}
                    viewOnly
                    coordinates={false}
                    animation={{ enabled: false }}
                  />
                </div>
                <div
                  style={{
                    border: "1px solid var(--ui-border)",
                    borderRadius: 8,
                    background: "var(--ui-surface-subtle)",
                    padding: "10px 12px",
                    minHeight: 88,
                  }}
                >
                  <Group justify="space-between" mb={6} wrap="nowrap" gap="xs">
                    <Text size="sm" fw={700} truncate>
                      {selected.family}
                    </Text>
                    <Badge size="sm" variant="light" style={{ flex: "none" }}>
                      {selected.eco}
                    </Badge>
                  </Group>
                  {selected.variation && (
                    <Text size="xs" c="dimmed" mb={4} truncate>
                      {selected.variation}
                    </Text>
                  )}
                  <Text
                    size="xs"
                    ff="monospace"
                    style={{ lineHeight: 1.45, color: "var(--ui-ink)" }}
                  >
                    {selected.pgn}
                  </Text>
                </div>
              </>
            )}
          </Stack>
        </Group>

        <Group justify="flex-end" gap="sm" pt={4}>
          <Button variant="default" size="sm" onClick={onClose}>
            Cancel
          </Button>
          <Button size="sm" px="lg" onClick={handleConfirm} disabled={!selected}>
            OK
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
