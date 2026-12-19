import {
  Button,
  Group,
  Modal,
  NumberInput,
  Select,
  Stack,
  Text,
} from "@mantine/core";
import { useState } from "react";
import { Chessground } from "@/chessground/Chessground";
import openingTrainingData from "@/data/openingTraining.json";

const THEME_OPTIONS = openingTrainingData.slice(0, 39).map((entry) => ({
  value: entry.pgn,
  label: `${entry.family} (${entry.eco})`,
}));

export function ThemeBlitzModal({
  opened,
  onClose,
  onStart,
}: {
  opened: boolean;
  onClose: () => void;
  onStart: (opts: { name: string; pgn: string; minutes: number; increment: number; side: "white" | "black" }) => void;
}) {
  const [selectedPgn, setSelectedPgn] = useState(THEME_OPTIONS[0]?.value ?? "1. e4 e5");
  const [minutes, setMinutes] = useState(3);
  const [increment, setIncrement] = useState(2);
  const [side, setSide] = useState<"white" | "black">("white");

  const chosen = THEME_OPTIONS.find((o) => o.value === selectedPgn) ?? THEME_OPTIONS[0];

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={700} size="md">
          Theme Blitz
        </Text>
      }
      size={460}
      centered
      padding="lg"
    >
      <Stack gap="sm">
        <Text size="xs" c="dimmed">
          Play rapid blitz games starting from a chosen opening theme position.
        </Text>

        <Select
          size="sm"
          label="Opening theme"
          searchable
          value={selectedPgn}
          onChange={(v) => v && setSelectedPgn(v)}
          data={THEME_OPTIONS}
        />

        <Group grow>
          <NumberInput
            size="sm"
            label="Minutes"
            min={1}
            max={60}
            value={minutes}
            onChange={(v) => setMinutes(typeof v === "number" ? v : 3)}
          />
          <NumberInput
            size="sm"
            label="Increment (s)"
            min={0}
            max={30}
            value={increment}
            onChange={(v) => setIncrement(typeof v === "number" ? v : 2)}
          />
        </Group>

        <Select
          size="sm"
          label="Play as"
          value={side}
          onChange={(v) => setSide((v as "white" | "black") || "white")}
          data={[
            { value: "white", label: "White" },
            { value: "black", label: "Black" },
          ]}
        />

        <div style={{ display: "none" }}>
          <Chessground viewOnly />
        </div>

        <Group justify="flex-end" mt="xs">
          <Button variant="default" size="sm" onClick={onClose}>
            Cancel
          </Button>
          <Button
            size="sm"
            onClick={() => {
              onStart({
                name: chosen?.label ?? "Theme Blitz",
                pgn: selectedPgn,
                minutes,
                increment,
                side,
              });
              onClose();
            }}
          >
            Start Blitz
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
