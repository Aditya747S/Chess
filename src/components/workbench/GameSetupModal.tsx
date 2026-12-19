import {
  Button,
  Checkbox,
  Divider,
  FileInput,
  Group,
  Modal,
  NumberInput,
  ScrollArea,
  Stack,
  Text,
} from "@mantine/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useAtom } from "jotai";
import { useEffect, useState } from "react";
import {
  gameOpeningBookEnabledAtom,
  gameOpeningBookMaxPlyAtom,
  gameOpeningBookPathAtom,
  gamePlayer1SettingsAtom,
  gamePlayer2SettingsAtom,
  gameSameTimeControlAtom,
  flipBoardAfterMoveAtom,
} from "@/state/atoms";
import { OpponentForm, type OpponentSettings } from "../boards/OpponentForm";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const PRESET_TIME = {
  blitz: { seconds: 180_000, increment: 2_000 },
  long: { seconds: 900_000, increment: 10_000 },
};

const named = (settings: OpponentSettings, fallback: string): OpponentSettings =>
  settings.type === "human" && (!settings.name || settings.name === "Player")
    ? { ...settings, name: fallback }
    : settings;

/** All game setup lives in the ribbon; the board dock stays dedicated to notation. */
export function GameSetupModal({
  opened,
  preset,
  onClose,
  onStart,
}: {
  opened: boolean;
  preset: "blitz" | "long" | null;
  onClose: () => void;
  onStart: (players: { white: OpponentSettings; black: OpponentSettings }) => void;
}) {
  const [savedWhite, setSavedWhite] = useAtom(gamePlayer1SettingsAtom);
  const [savedBlack, setSavedBlack] = useAtom(gamePlayer2SettingsAtom);
  const [savedSameTime, setSavedSameTime] = useAtom(gameSameTimeControlAtom);
  const [flipBoardAfterMove, setFlipBoardAfterMove] = useAtom(flipBoardAfterMoveAtom);
  const [openingBookEnabled, setOpeningBookEnabled] = useAtom(gameOpeningBookEnabledAtom);
  const [openingBookPath, setOpeningBookPath] = useAtom(gameOpeningBookPathAtom);
  const [openingBookMaxPly, setOpeningBookMaxPly] = useAtom(gameOpeningBookMaxPlyAtom);
  const [white, setWhite] = useState<OpponentSettings>(savedWhite);
  const [black, setBlack] = useState<OpponentSettings>(savedBlack);
  const [sameTime, setSameTime] = useState(savedSameTime);

  useEffect(() => {
    if (!opened) return;
    const timeControl = preset ? PRESET_TIME[preset] : undefined;
    setWhite(named(timeControl ? { ...savedWhite, timeControl } : savedWhite, "White"));
    setBlack(named(timeControl ? { ...savedBlack, timeControl } : savedBlack, "Black"));
    setSameTime(timeControl ? true : savedSameTime);
  }, [opened, preset, savedWhite, savedBlack, savedSameTime]);

  async function selectOpeningBook() {
    if (!IS_TAURI) return;
    const selected = await open({
      multiple: false,
      filters: [{ name: "Opening Book", extensions: ["pgn", "epd", "bin", "zip"] }],
    });
    if (typeof selected === "string") {
      setOpeningBookPath(selected);
    }
  }

  function startGame() {
    setSavedWhite(white);
    setSavedBlack(black);
    setSavedSameTime(sameTime);
    onStart({ white, black });
  }

  return (
    <Modal opened={opened} onClose={onClose} title="Game Setup" size="xl" centered>
      <ScrollArea.Autosize mah="68vh" offsetScrollbars>
        <Stack gap="sm" pr={4}>
          <Text size="xs" c="dimmed">
            Set up players, clocks and opening book here. The right-hand dock stays dedicated to
            notation and navigation.
          </Text>
          <Group align="flex-start" gap="md" wrap="nowrap">
            <Stack gap={6} flex={1} miw={0}>
              <Text size="sm" fw={700} c="blue.8">
                White
              </Text>
              <OpponentForm
                sameTimeControl={sameTime}
                opponent={white}
                setOpponent={setWhite}
                setOtherOpponent={setBlack}
              />
            </Stack>
            <Divider orientation="vertical" />
            <Stack gap={6} flex={1} miw={0}>
              <Text size="sm" fw={700} c="blue.8">
                Black
              </Text>
              <OpponentForm
                sameTimeControl={sameTime}
                opponent={black}
                setOpponent={setBlack}
                setOtherOpponent={setWhite}
              />
            </Stack>
          </Group>
          <Divider />
          <Checkbox
            label="Use the same time control for both sides"
            checked={sameTime}
            onChange={(e) => {
              const checked = e.currentTarget.checked;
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
          <Checkbox
            label="Automatically flip the board after each turn in player vs. player games"
            checked={flipBoardAfterMove}
            onChange={(event) => setFlipBoardAfterMove(event.currentTarget.checked)}
          />
          <Divider />
          <Checkbox
            label="Use an opening book"
            checked={openingBookEnabled}
            onChange={(e) => setOpeningBookEnabled(e.currentTarget.checked)}
          />
          {openingBookEnabled && (
            <>
              <FileInput
                label="Opening book (.pgn / .epd / .bin / .zip)"
                placeholder={
                  openingBookPath || (IS_TAURI ? "Choose a file" : "Available in the desktop app")
                }
                value={null}
                onClick={selectOpeningBook}
                readOnly
              />
              {openingBookPath?.includes(".bin") && (
                <NumberInput
                  label="Polyglot max plies"
                  description="Maximum plies from the starting position where the opening book is used."
                  min={1}
                  value={openingBookMaxPly}
                  onChange={(value) => {
                    if (typeof value === "number" && Number.isFinite(value)) {
                      setOpeningBookMaxPly(Math.max(1, Math.trunc(value)));
                    }
                  }}
                />
              )}
            </>
          )}
          <Group justify="flex-end" gap="xs" pt={4}>
            <Button variant="default" onClick={onClose}>
              Cancel
            </Button>
            <Button onClick={startGame}>Start Game</Button>
          </Group>
        </Stack>
      </ScrollArea.Autosize>
    </Modal>
  );
}
