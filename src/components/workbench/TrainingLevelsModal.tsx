import {
  Button,
  Divider,
  Group,
  Modal,
  Paper,
  SegmentedControl,
  Select,
  Slider,
  Stack,
  Text,
} from "@mantine/core";
import { useEffect, useState } from "react";

export type TrainingLevelMode = "sparring" | "friend" | "handicap";

const MODE_LABELS: Record<TrainingLevelMode, { title: string; desc: string }> = {
  sparring: {
    title: "Sparring",
    desc: "Fixed target strength opponent designed for practical, instructive training games.",
  },
  friend: {
    title: "Friend Mode",
    desc: "Adaptive opponent whose playing strength scales smoothly around your selected Elo target.",
  },
  handicap: {
    title: "Handicap & Fun",
    desc: "Configure reduced engine strength, depth cap, or a classic material-odds starting position.",
  },
};

const HANDICAP_PRESETS: {
  value: string;
  label: string;
  group: string;
  desc: string;
  fen?: string;
}[] = [
  {
    value: "none",
    label: "No material odds",
    group: "Standard",
    desc: "Equal starting position — adjust Elo and search depth only.",
  },
  {
    value: "pawn-f7",
    label: "Pawn odds (f7)",
    group: "Pawn Odds",
    desc: "Black starts without the f7 pawn.",
    fen: "rnbqkbnr/ppppp1pp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "pawn-move-f7",
    label: "Pawn and move (f7 + e4)",
    group: "Pawn Odds",
    desc: "Black drops f7 and White starts with e4 already played (White to move).",
    fen: "rnbqkbnr/ppppp1pp/8/8/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "pawns-fg",
    label: "Two pawns (f7 + g7)",
    group: "Pawn Odds",
    desc: "Black starts without both kingside pawns f7 and g7.",
    fen: "rnbqkbnr/ppppp2p/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "pawns-ah",
    label: "Wing pawns (a7 + h7)",
    group: "Pawn Odds",
    desc: "Black starts without the a7 and h7 rook pawns.",
    fen: "rnbqkbnr/1pppppp1/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "knight-b8",
    label: "Knight odds (b8)",
    group: "Minor Piece Odds",
    desc: "Black starts without the queenside knight.",
    fen: "r1bqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "knight-g8",
    label: "Knight odds (g8)",
    group: "Minor Piece Odds",
    desc: "Black starts without the kingside knight.",
    fen: "rnbqkb1r/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "bishop-c8",
    label: "Bishop odds (c8)",
    group: "Minor Piece Odds",
    desc: "Black starts without the light-squared bishop.",
    fen: "rn1qkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "bishop-f8",
    label: "Bishop odds (f8)",
    group: "Minor Piece Odds",
    desc: "Black starts without the dark-squared bishop.",
    fen: "rnbqk1nr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "two-knights",
    label: "Two knights (b8 + g8)",
    group: "Minor Piece Odds",
    desc: "Black starts without either knight.",
    fen: "r1bqkb1r/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "rook-a8",
    label: "Rook odds (a8)",
    group: "Major Piece Odds",
    desc: "Black starts without the queenside rook (no queenside castling).",
    fen: "1nbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQk - 0 1",
  },
  {
    value: "rook-h8",
    label: "Rook odds (h8)",
    group: "Major Piece Odds",
    desc: "Black starts without the kingside rook (no kingside castling).",
    fen: "rnbqkbn1/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQq - 0 1",
  },
  {
    value: "rook-pawn",
    label: "Rook + pawn (a8 + f7)",
    group: "Major Piece Odds",
    desc: "Black drops the a8 rook and the f7 pawn.",
    fen: "1nbqkbnr/ppppp1pp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQk - 0 1",
  },
  {
    value: "rook-knight",
    label: "Rook + knight (a8 + b8)",
    group: "Major Piece Odds",
    desc: "Black starts without the queenside rook and knight.",
    fen: "2bqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQk - 0 1",
  },
  {
    value: "two-rooks",
    label: "Two rooks (a8 + h8)",
    group: "Major Piece Odds",
    desc: "Black starts without both rooks.",
    fen: "1nbqkbn1/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQ - 0 1",
  },
  {
    value: "queen",
    label: "Queen odds (d8)",
    group: "Major Piece Odds",
    desc: "Black starts without the queen.",
    fen: "rnb1kbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "queen-rook",
    label: "Queen + rook (d8 + a8)",
    group: "Major Piece Odds",
    desc: "Black starts without the queen and queenside rook.",
    fen: "1nb1kbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQk - 0 1",
  },
  {
    value: "extra-move",
    label: "Extra move (e4, White to move)",
    group: "Fun Challenges",
    desc: "White opens with e4 already on the board and keeps the move.",
    fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "no-black-minors",
    label: "No minor pieces for Black",
    group: "Fun Challenges",
    desc: "Black plays without bishops or knights.",
    fen: "r2qk2r/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "no-black-pawns",
    label: "No pawns for Black",
    group: "Fun Challenges",
    desc: "Black starts with pieces only and zero pawns.",
    fen: "rnbqkbnr/8/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  },
  {
    value: "pawns-vs-queen",
    label: "8 pawns vs Queen & King",
    group: "Fun Challenges",
    desc: "White has a King and 8 pawns against Black's King and Queen.",
    fen: "3qk3/8/8/8/8/8/PPPPPPPP/4K3 w - - 0 1",
  },
];

export function TrainingLevelsModal({
  opened,
  initialMode = "sparring",
  onClose,
  onStart,
}: {
  opened: boolean;
  initialMode?: TrainingLevelMode;
  onClose: () => void;
  onStart: (opts: {
    mode: TrainingLevelMode;
    elo: number;
    depth: number;
    oddsFen?: string;
    label: string;
  }) => void;
}) {
  const [mode, setMode] = useState<TrainingLevelMode>(initialMode);
  const [elo, setElo] = useState(1400);
  const [depth, setDepth] = useState(4);
  const [odds, setOdds] = useState<string>("none");

  useEffect(() => {
    setMode(initialMode);
  }, [initialMode, opened]);

  const selectedPreset =
    HANDICAP_PRESETS.find((p) => p.value === odds) ?? HANDICAP_PRESETS[0];

  const groupedSelectData = [
    "Standard",
    "Pawn Odds",
    "Minor Piece Odds",
    "Major Piece Odds",
    "Fun Challenges",
  ].map((group) => ({
    group,
    items: HANDICAP_PRESETS.filter((p) => p.group === group).map((p) => ({
      value: p.value,
      label: p.label,
    })),
  }));

  const info = MODE_LABELS[mode];

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={600} size="sm" lts={0.2}>
          Training Levels
        </Text>
      }
      size={500}
      radius="xs"
      centered
      padding="md"
    >
      <Stack gap="sm">
        <SegmentedControl
          fullWidth
          size="xs"
          radius="xs"
          value={mode}
          onChange={(v) => setMode(v as TrainingLevelMode)}
          data={[
            { label: "Sparring", value: "sparring" },
            { label: "Friend Mode", value: "friend" },
            { label: "Handicap & Fun", value: "handicap" },
          ]}
        />

        <Text size="xs" c="dimmed" lh={1.45}>
          {info.desc}
        </Text>

        <Paper
          withBorder
          radius="xs"
          p="sm"
          style={{ background: "var(--ui-surface-subtle)" }}
        >
          <Stack gap="md">
            <Stack gap={6}>
              <Group justify="space-between" align="baseline">
                <Text size="xs" fw={600}>
                  Target Strength (UCI Elo)
                </Text>
                <Text size="xs" fw={700} ff="monospace">
                  {elo} Elo
                </Text>
              </Group>
              <Slider
                size="sm"
                min={800}
                max={2600}
                step={50}
                value={elo}
                onChange={setElo}
                marks={[
                  { value: 800, label: "800" },
                  { value: 1400, label: "1400" },
                  { value: 2000, label: "2000" },
                  { value: 2600, label: "2600" },
                ]}
                styles={{ markLabel: { fontSize: 10, fontFamily: "var(--ui-mono)" } }}
              />
            </Stack>

            <Divider color="var(--ui-border-subtle)" mt={4} />

            <Stack gap={6}>
              <Group justify="space-between" align="baseline">
                <Text size="xs" fw={600}>
                  Search Depth Cap
                </Text>
                <Text size="xs" fw={700} ff="monospace">
                  Depth {depth}
                </Text>
              </Group>
              <Slider size="sm" min={1} max={14} step={1} value={depth} onChange={setDepth} />
            </Stack>

            {mode === "handicap" && (
              <>
                <Divider color="var(--ui-border-subtle)" />
                <Stack gap={4}>
                  <Select
                    label="Handicap / Material Odds Preset"
                    size="xs"
                    radius="xs"
                    searchable
                    data={groupedSelectData}
                    value={odds}
                    onChange={(v) => setOdds(v ?? "none")}
                  />
                  <Text size="11px" c="dimmed">
                    {selectedPreset.desc}
                  </Text>
                </Stack>
              </>
            )}
          </Stack>
        </Paper>

        <Group justify="flex-end" gap="xs" pt={4}>
          <Button variant="default" size="xs" radius="xs" onClick={onClose}>
            Cancel
          </Button>
          <Button
            size="xs"
            radius="xs"
            onClick={() => {
              onStart({
                mode,
                elo,
                depth,
                oddsFen: mode === "handicap" ? selectedPreset.fen : undefined,
                label:
                  mode === "handicap" && selectedPreset.value !== "none"
                    ? `${info.title}: ${selectedPreset.label} (${elo})`
                    : `${info.title} (${elo})`,
              });
              onClose();
            }}
          >
            Start Game
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
