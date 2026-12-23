import {
  ActionIcon,
  Badge,
  Center,
  Checkbox,
  Group,
  Paper,
  ScrollArea,
  Stack,
  Text,
} from "@mantine/core";
import { IconCloud, IconCpu, IconPin, IconPinned } from "@tabler/icons-react";
import { Link } from "@tanstack/react-router";
import { useAtom, useAtomValue, getDefaultStore } from "jotai";
import { memo, useContext, useMemo, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { commands } from "@/bindings";
import LocalImage from "@/components/common/LocalImage";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { VariantEngineModal } from "@/components/engines/VariantEngineModal";
import {
  activeTabAtom,
  currentGameIdAtom,
  currentGameStateAtom,
  currentPlayersAtom,
  enginesAtom,
  pinnedEngineIdsAtom,
  tabEngineSettingsFamily,
} from "@/state/atoms";
import { type Engine, engineSupportsVariant, killEngine, stopEngine } from "@/utils/engines";
import { rulesFromVariant, variantInfo } from "@/utils/variants";

function EngineBox({
  engine,
  toggleEnabled,
  gameColor,
  onStopGame,
  pinned,
  togglePinned,
}: {
  engine: Engine;
  toggleEnabled: () => void;
  gameColor?: "white" | "black";
  onStopGame: () => void;
  pinned: boolean;
  togglePinned: () => void;
}) {
  const { t } = useTranslation();

  return (
    <Paper
      withBorder
      p="sm"
      w="100%"
      h="3rem"
      title={
        gameColor ? `Engine is playing ${gameColor} in this game. Click to stop it.` : undefined
      }
      onClick={() => {
        if (gameColor) {
          onStopGame();
          return;
        }
        // The parent disables the engine before releasing its process, so
        // EvalListener cannot restart the search in between.
        toggleEnabled();
      }}
      style={{ cursor: "pointer" }}
    >
      <Group wrap="nowrap">
        <Checkbox checked={!!engine.loaded || !!gameColor} onChange={() => {}} />
        {engine.image ? (
          <LocalImage src={engine.image} alt={engine.name} w="1.5rem" />
        ) : engine.type !== "local" ? (
          <IconCloud size="1.5rem" />
        ) : (
          <IconCpu size="1.5rem" />
        )}
        <Text lineClamp={1} fz="sm">
          {engine.name}
        </Text>
        {gameColor && (
          <Badge size="xs" variant="light" color="teal" ml="auto">
            Game
          </Badge>
        )}
        <ActionIcon
          size="sm"
          ml={gameColor ? undefined : "auto"}
          variant={pinned ? "light" : "subtle"}
          title={t(pinned ? "Engines.Unpin" : "Engines.Pin")}
          onClick={(event) => {
            event.stopPropagation();
            togglePinned();
          }}
        >
          {pinned ? <IconPinned size="1rem" /> : <IconPin size="1rem" />}
        </ActionIcon>
      </Group>
    </Paper>
  );
}

function EngineSelection() {
  const [engines, setEngines] = useAtom(enginesAtom);
  const treeStore = useContext(TreeStateContext);
  const variant = useStore(treeStore!, (s) => s.headers.variant);
  const isVariantPosition = rulesFromVariant(variant) !== "chess";
  const [rejectedEngine, setRejectedEngine] = useState<Engine | null>(null);
  const players = useAtomValue(currentPlayersAtom);
  const gameState = useAtomValue(currentGameStateAtom);
  const gameId = useAtomValue(currentGameIdAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const jotaiStore = getDefaultStore();
  const [pinnedIds, setPinnedIds] = useAtom(pinnedEngineIdsAtom);
  const pinned = useMemo(() => new Set(pinnedIds), [pinnedIds]);

  const togglePinned = (engine: Engine) => {
    const isPinned = pinned.has(engine.id);
    setPinnedIds(isPinned ? pinnedIds.filter((id) => id !== engine.id) : [...pinnedIds, engine.id]);
    // Pinning means "always want it": make sure it is actually loaded.
    if (!isPinned && !engine.loaded) {
      setEngines(async (prev) =>
        (await prev).map((e) => (e.id === engine.id ? { ...e, loaded: true } : e)),
      );
    }
  };

  // Engines the user is currently playing against, so they show as active and can be stopped.
  const gameColors = useMemo(() => {
    const colors = new Map<string, "white" | "black">();
    if (gameState !== "playing") return colors;
    for (const color of ["white", "black"] as const) {
      const player = players[color];
      if (player.type === "engine" && player.engine) {
        colors.set(player.engine.id, color);
      }
    }
    return colors;
  }, [players, gameState]);

  function stopGameEngine(engine: Engine, color: "white" | "black") {
    // Disable first: EvalListener must not restart the search while the
    // playing engine is being stopped.
    jotaiStore.set(
      tabEngineSettingsFamily({
        tab: activeTab!,
        engineId: engine.id,
        defaultSettings: engine.type === "local" ? (engine.settings ?? []) : undefined,
        defaultGo: engine.go ?? undefined,
      }),
      (prev) => ({ ...prev, enabled: false }),
    );
    setEngines(async (prev) =>
      (await prev).map((e) => (e.id === engine.id ? { ...e, loaded: false } : e)),
    );
    if (engine.type === "local") {
      void stopEngine(engine, activeTab!).catch(() => {});
    }
    if (gameId) {
      void commands.resignGame(gameId, color);
    }
  }

  const compatibleEngines = useMemo(
    () => (engines ?? []).filter((e) => engineSupportsVariant(e, variant)),
    [engines, variant],
  );

  if (!engines) return null;

  return (
    <>
      <VariantEngineModal
        opened={rejectedEngine !== null}
        onClose={() => setRejectedEngine(null)}
        rejectedEngineName={rejectedEngine?.name ?? "This engine"}
        variantLabel={variantInfo(variant).label}
        compatibleEngines={compatibleEngines}
        onSelectEngine={(engine) => {
          setEngines(async (prev) =>
            (await prev).map((e) => (e.id === engine.id ? { ...e, loaded: true } : e)),
          );
        }}
      />

      {engines.length === 0 && (
        <Center>
          <Text>
            <Trans
              i18nKey="Engines.Selection.None"
              components={{
                addEngineLink: <Link to="/engines" />,
              }}
            />
          </Text>
        </Center>
      )}

      <ScrollArea h={250} scrollbars="y">
        <Stack gap="xs" align="center" w="100%">
          {engines.map((engine) => {
            const gameColor = gameColors.get(engine.id);
            return (
              <EngineBox
                key={engine.id}
                engine={engine}
                gameColor={gameColor}
                pinned={pinned.has(engine.id)}
                togglePinned={() => togglePinned(engine)}
                onStopGame={() => gameColor && stopGameEngine(engine, gameColor)}
                toggleEnabled={() => {
                  if (
                    !engine.loaded &&
                    isVariantPosition &&
                    !engineSupportsVariant(engine, variant)
                  ) {
                    setRejectedEngine(engine);
                    return;
                  }
                  const wasLoaded = Boolean(engine.loaded);
                  if (wasLoaded) {
                    jotaiStore.set(
                      tabEngineSettingsFamily({
                        tab: activeTab!,
                        engineId: engine.id,
                        defaultSettings:
                          engine.type === "local" ? (engine.settings ?? []) : undefined,
                        defaultGo: engine.go ?? undefined,
                      }),
                      (prev) => ({ ...prev, enabled: false }),
                    );
                  }
                  setEngines(async (prev) =>
                    (await prev).map((e) => (e.id === engine.id ? { ...e, loaded: !e.loaded } : e)),
                  );
                  if (wasLoaded && engine.type === "local") {
                    void killEngine(engine, activeTab!).catch(() => {});
                  }
                }}
              />
            );
          })}
        </Stack>
      </ScrollArea>
    </>
  );
}

export default memo(EngineSelection);
