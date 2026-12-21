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
import { useTranslation } from "react-i18next";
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
  const { t } = useTranslation();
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
          {t("Training.ThemeBlitz")}
        </Text>
      }
      size={460}
      centered
      padding="lg"
    >
      <Stack gap="sm">
        <Text size="xs" c="dimmed">
          {t("Training.ThemeBlitzDesc")}
        </Text>

        <Select
          size="sm"
          label={t("Training.OpeningTheme")}
          searchable
          value={selectedPgn}
          onChange={(v) => v && setSelectedPgn(v)}
          data={THEME_OPTIONS}
        />

        <Group grow>
          <NumberInput
            size="sm"
            label={t("Training.Minutes")}
            min={1}
            max={60}
            value={minutes}
            onChange={(v) => setMinutes(typeof v === "number" ? v : 3)}
          />
          <NumberInput
            size="sm"
            label={t("Training.IncrementSecondsShort")}
            min={0}
            max={30}
            value={increment}
            onChange={(v) => setIncrement(typeof v === "number" ? v : 2)}
          />
        </Group>

        <Select
          size="sm"
          label={t("Training.PlayAs")}
          value={side}
          onChange={(v) => setSide((v as "white" | "black") || "white")}
          data={[
            { value: "white", label: t("Fen.White") },
            { value: "black", label: t("Fen.Black") },
          ]}
        />

        <div style={{ display: "none" }}>
          <Chessground viewOnly />
        </div>

        <Group justify="flex-end" mt="xs">
          <Button variant="default" size="sm" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
          <Button
            size="sm"
            onClick={() => {
              onStart({
                name: chosen?.label ?? t("Training.ThemeBlitz"),
                pgn: selectedPgn,
                minutes,
                increment,
                side,
              });
              onClose();
            }}
          >
            {t("Training.StartBlitz")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
