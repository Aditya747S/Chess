import { Button, Checkbox, Divider, Group, Modal, SimpleGrid, Stack, Text } from "@mantine/core";
import { useAtom } from "jotai";
import { useEffect, useState } from "react";
import {
  gamePlayer1SettingsAtom,
  gamePlayer2SettingsAtom,
  gameSameTimeControlAtom,
  flipBoardAfterMoveAtom,
} from "@/state/atoms";
import { OpponentForm, type OpponentSettings } from "../boards/OpponentForm";

const QUICK_PRESETS = [
  { label: "1 + 0", minutes: 1, increment: 0 },
  { label: "3 + 2", minutes: 3, increment: 2 },
  { label: "5 + 0", minutes: 5, increment: 0 },
  { label: "10 + 5", minutes: 10, increment: 5 },
  { label: "15 + 10", minutes: 15, increment: 10 },
  { label: "30 + 0", minutes: 30, increment: 0 },
];

const named = (settings: OpponentSettings, fallback: string): OpponentSettings =>
  settings.type === "human" && (!settings.name || settings.name === "Player")
    ? { ...settings, name: fallback }
    : settings;

export function CustomTimeModal({
  opened,
  onClose,
  onStart,
}: {
  opened: boolean;
  onClose: () => void;
  onStart: (players: { white: OpponentSettings; black: OpponentSettings }) => void;
}) {
  const [savedWhite, setSavedWhite] = useAtom(gamePlayer1SettingsAtom);
  const [savedBlack, setSavedBlack] = useAtom(gamePlayer2SettingsAtom);
  const [savedSameTime, setSavedSameTime] = useAtom(gameSameTimeControlAtom);
  const [flipBoardAfterMove, setFlipBoardAfterMove] = useAtom(flipBoardAfterMoveAtom);
  const [white, setWhite] = useState<OpponentSettings>(savedWhite);
  const [black, setBlack] = useState<OpponentSettings>(savedBlack);
  const [sameTime, setSameTime] = useState(savedSameTime);

  useEffect(() => {
    if (!opened) return;
    setWhite(savedWhite);
    setBlack(savedBlack);
    setSameTime(savedSameTime);
  }, [opened, savedWhite, savedBlack, savedSameTime]);

  function applyPreset(minutes: number, increment: number) {
    const timeControl = {
      seconds: minutes * 60 * 1000,
      increment: increment * 1000,
    };
    setWhite((prev) => ({ ...prev, timeControl: { ...timeControl } }));
    setBlack((prev) => ({ ...prev, timeControl: { ...timeControl } }));
    setSameTime(true);
  }

  function startGame() {
    const nextWhite = named(white, "White");
    const nextBlack = named(black, "Black");
    setSavedWhite(nextWhite);
    setSavedBlack(nextBlack);
    setSavedSameTime(sameTime);
    onStart({ white: nextWhite, black: nextBlack });
  }

  return (
    <Modal opened={opened} onClose={onClose} title="Custom Time Control" size="xl" centered>
      <Stack gap="md">
        <div>
          <Text size="xs" c="dimmed" mb={6}>
            Quick presets apply to both sides. Set each side independently to give an engine a
            different clock from its human opponent.
          </Text>
          <SimpleGrid cols={3} spacing={6}>
            {QUICK_PRESETS.map((preset) => (
              <Button key={preset.label} size="xs" variant="default" onClick={() => applyPreset(preset.minutes, preset.increment)}>
                {preset.label}
              </Button>
            ))}
          </SimpleGrid>
        </div>

        <Checkbox
          label="Automatically flip the board after each turn in player vs. player games"
          checked={flipBoardAfterMove}
          onChange={(event) => setFlipBoardAfterMove(event.currentTarget.checked)}
        />

        <Checkbox
          label="Use the same time control for both sides"
          checked={sameTime}
          onChange={(event) => {
            const checked = event.currentTarget.checked;
            setSameTime(checked);
            if (checked) {
              setBlack((prev) => ({
                ...prev,
                timeControl: white.timeControl ? { ...white.timeControl } : undefined,
                timeUnit: white.timeUnit,
                incrementUnit: white.incrementUnit,
              }));
            }
          }}
        />

        <Divider />
        <Group align="flex-start" gap="md" wrap="nowrap">
          <Stack gap={6} flex={1} miw={0}>
            <Text size="sm" fw={700} c="blue.8">White</Text>
            <OpponentForm
              sameTimeControl={sameTime}
              opponent={white}
              setOpponent={setWhite}
              setOtherOpponent={setBlack}
            />
          </Stack>
          <Divider orientation="vertical" />
          <Stack gap={6} flex={1} miw={0}>
            <Text size="sm" fw={700} c="blue.8">Black</Text>
            <OpponentForm
              sameTimeControl={sameTime}
              opponent={black}
              setOpponent={setBlack}
              setOtherOpponent={setWhite}
            />
          </Stack>
        </Group>

        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={onClose}>Cancel</Button>
          <Button onClick={startGame}>Start Game</Button>
        </Group>
      </Stack>
    </Modal>
  );
}
