import {
  Alert,
  Button,
  Checkbox,
  Divider,
  FileInput,
  Group,
  Modal,
  NumberInput,
  ScrollArea,
  Select,
  Stack,
  Text,
} from "@mantine/core";
import { resolve } from "@tauri-apps/api/path";
import { open } from "@tauri-apps/plugin-dialog";
import { useAtom, useAtomValue } from "jotai";
import { useEffect, useState } from "react";
import {
  defaultEngineMatrixAtom,
  enginesAtom,
  gameOpeningBookEnabledAtom,
  gameOpeningBookMaxPlyAtom,
  gameOpeningBookPathAtom,
  gamePlayer1SettingsAtom,
  gamePlayer2SettingsAtom,
  gameSameTimeControlAtom,
  flipBoardAfterMoveAtom,
} from "@/state/atoms";
import { speedFromSeconds } from "@/utils/datasetAnalysis";
import { getOpeningsDir } from "@/utils/directories";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import { engineSupportsVariant, type LocalEngine } from "@/utils/engines";
import { type VariantKey, variantInfo, variantKey, VARIANTS } from "@/utils/variants";
import { DEFAULT_TIME_CONTROL, OpponentForm, type OpponentSettings } from "../boards/OpponentForm";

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
  initialVariant,
  onClose,
  onStart,
}: {
  opened: boolean;
  preset: "blitz" | "long" | null;
  initialVariant?: VariantKey;
  onClose: () => void;
  onStart: (
    players: { white: OpponentSettings; black: OpponentSettings },
    variant: VariantKey,
  ) => void;
}) {
  const [savedWhite, setSavedWhite] = useAtom(gamePlayer1SettingsAtom);
  const [savedBlack, setSavedBlack] = useAtom(gamePlayer2SettingsAtom);
  const [savedSameTime, setSavedSameTime] = useAtom(gameSameTimeControlAtom);
  const [flipBoardAfterMove, setFlipBoardAfterMove] = useAtom(flipBoardAfterMoveAtom);
  const [openingBookEnabled, setOpeningBookEnabled] = useAtom(gameOpeningBookEnabledAtom);
  const [openingBookPath, setOpeningBookPath] = useAtom(gameOpeningBookPathAtom);
  const [openingBookMaxPly, setOpeningBookMaxPly] = useAtom(gameOpeningBookMaxPlyAtom);
  const engines = useAtomValue(enginesAtom);
  const defaultEngines = useAtomValue(defaultEngineMatrixAtom);
  const [variant, setVariant] = useState<VariantKey>("standard");
  const [white, setWhite] = useState<OpponentSettings>(savedWhite);
  const [black, setBlack] = useState<OpponentSettings>(savedBlack);
  const [sameTime, setSameTime] = useState(savedSameTime);

  useEffect(() => {
    if (opened && initialVariant) setVariant(initialVariant);
  }, [opened, initialVariant]);

  useEffect(() => {
    if (!opened) return;
    const timeControl = preset ? PRESET_TIME[preset] : undefined;
    setWhite(named(timeControl ? { ...savedWhite, timeControl } : savedWhite, "White"));
    setBlack(named(timeControl ? { ...savedBlack, timeControl } : savedBlack, "Black"));
    setSameTime(timeControl ? true : savedSameTime);
  }, [opened, preset, savedWhite, savedBlack, savedSameTime]);

  useEffect(() => {
    if (!opened) return;
    const timeControl = white.timeControl ?? DEFAULT_TIME_CONTROL;
    const speed = speedFromSeconds(
      timeControl.seconds / 1000,
      (timeControl.increment ?? 0) / 1000,
    );
    const engineId = defaultEngines[variantKey(variant)]?.[speed];
    const engine = engines?.find(
      (item): item is LocalEngine => item.type === "local" && item.id === engineId,
    );
    if (!engine) return;
    const needsEngine = (player: OpponentSettings) =>
      player.type === "engine" && !engineSupportsVariant(player.engine, variant);
    setWhite((prev) => (needsEngine(prev) ? { ...prev, engine } : prev));
    setBlack((prev) => (needsEngine(prev) ? { ...prev, engine } : prev));
  }, [opened, variant, defaultEngines, engines]);

  // Default the opening book to the bundled book, kept in the app data dir.
  useEffect(() => {
    if (!opened || !IS_TAURI) return;
    void getOpeningsDir()
      .then((dir) => resolve(dir, "opening-training-book.pgn"))
      .then((path) => {
        // Migrate the old bundled-resource path (often a temp dir) to the app data copy.
        if (!openingBookPath || openingBookPath.endsWith("opening-training-book.pgn")) {
          if (openingBookPath !== path) setOpeningBookPath(path);
        }
      })
      .catch(() => {});
  }, [opened, openingBookPath, setOpeningBookPath]);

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
    if (unsupportedEnginePlayers.length > 0) return;
    setSavedWhite(white);
    setSavedBlack(black);
    setSavedSameTime(sameTime);
    onStart({ white, black }, variant);
  }

  const selectedEngineIds = [white, black]
    .filter((player) => player.type === "engine")
    .map((player) => player.engine?.id);
  const [unsupportedEngineIds, setUnsupportedEngineIds] = useState<string[]>([]);

  // Ask the engines themselves which variants they can play, so custom
  // engines can be tested without hardcoded names or variant lists.
  useEffect(() => {
    if (!opened) return;
    let cancelled = false;
    const selected = (engines ?? []).filter(
      (engine): engine is LocalEngine =>
        engine.type === "local" && selectedEngineIds.includes(engine.id),
    );
    void Promise.all(
      selected.map(
        async (engine) =>
          [engine.id, await engineCanPlayVariant(engine, variant)] as const,
      ),
    ).then((results) => {
      if (cancelled) return;
      setUnsupportedEngineIds(results.filter(([, ok]) => !ok).map(([id]) => id));
    });
    return () => {
      cancelled = true;
    };
    // selectedEngineIds is derived from white/black above.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [opened, variant, engines, white, black]);

  const unsupportedEnginePlayers = (engines ?? []).filter((engine) =>
    unsupportedEngineIds.includes(engine.id),
  );

  return (
    <Modal opened={opened} onClose={onClose} title="Game Setup" size="xl" centered>
      <ScrollArea.Autosize mah="68vh" offsetScrollbars>
        <Stack gap="sm" pr={4}>
          <Text size="xs" c="dimmed">
            Set up players, clocks and opening book here. The right-hand dock stays dedicated to
            notation and navigation.
          </Text>
          <Select
            label="Variant"
            size="xs"
            radius="xs"
            data={VARIANTS.map((item) => ({ value: item.key, label: item.label }))}
            value={variant}
            onChange={(value) => setVariant((value as VariantKey | null) ?? "standard")}
          />
          <Text size="xs" c="dimmed" mt={-6}>
            {variantInfo(variant).summary}
          </Text>
          {unsupportedEnginePlayers.length > 0 && (
            <Alert color="red" variant="light" title="Engine does not support this variant">
              {unsupportedEnginePlayers.map((engine) => engine.name).join(", ")} only supports
              standard chess and Chess960. Install Fairy-Stockfish or choose a different
              opponent to play {variantInfo(variant).label}.
            </Alert>
          )}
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
            <Button onClick={startGame} disabled={unsupportedEnginePlayers.length > 0}>
              Start Game
            </Button>
          </Group>
        </Stack>
      </ScrollArea.Autosize>
    </Modal>
  );
}
