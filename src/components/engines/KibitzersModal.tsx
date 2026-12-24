import {
  ActionIcon,
  Alert,
  Badge,
  Button,
  Checkbox,
  Group,
  Modal,
  Paper,
  Popover,
  ScrollArea,
  Stack,
  Text,
  Tooltip,
} from "@mantine/core";
import {
  IconAlertTriangle,
  IconCloud,
  IconCpu,
  IconPlus,
  IconSettings,
  IconTrash,
} from "@tabler/icons-react";
import { useAtom, useAtomValue, getDefaultStore } from "jotai";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import LocalImage from "@/components/common/LocalImage";
import EngineSettingsForm, { type Settings } from "@/components/panels/analysis/EngineSettingsForm";
import {
  activeTabAtom,
  currentGameStateAtom,
  currentTabAtom,
  enginesAtom,
  kibitzerEnginesFamily,
  playingEngineIdsAtom,
  resolvedKibitzerMatrixAtom,
  tabEngineSettingsFamily,
} from "@/state/atoms";
import { calculationContextAtom } from "@/state/workbench";
import { type Engine, engineSupportsVariant } from "@/utils/engines";
import { findCompatibleKibitzers, findDefaultKibitzer } from "@/utils/kibitzers";
import { variantInfo } from "@/utils/variants";

function EngineRow({
  engine,
  checked,
  disabled,
  playing,
  isDefault,
  variant,
  onToggle,
  rightSection,
}: {
  engine: Engine;
  checked: boolean;
  disabled: boolean;
  playing: boolean;
  isDefault: boolean;
  variant: string | null;
  onToggle: () => void;
  rightSection?: React.ReactNode;
}) {
  const { t } = useTranslation();
  const supports = engineSupportsVariant(engine, variant);
  return (
    <Paper
      withBorder
      p="xs"
      onClick={disabled ? undefined : onToggle}
      style={{ cursor: disabled ? "default" : "pointer", opacity: disabled && !playing ? 0.55 : 1 }}
    >
      <Group wrap="nowrap" gap="xs">
        <Checkbox checked={checked} disabled={disabled} onChange={() => {}} />
        {engine.image ? (
          <LocalImage src={engine.image} alt={engine.name} w="1.3rem" />
        ) : engine.type !== "local" ? (
          <IconCloud size="1.3rem" />
        ) : (
          <IconCpu size="1.3rem" />
        )}
        <Text size="sm" lineClamp={1} style={{ flex: 1, minWidth: 0 }}>
          {engine.name}
        </Text>
        {rightSection}
        {playing && (
          <Badge size="xs" variant="light" color="teal">
            {t("Kibitzers.Playing")}
          </Badge>
        )}
        {!playing && isDefault && (
          <Badge size="xs" variant="light" color="blue">
            {t("Kibitzers.Default")}
          </Badge>
        )}
        {!playing && !supports && (
          <Badge size="xs" variant="light" color="gray">
            {t("Kibitzers.NoVariant", { variant: variantInfo(variant).label })}
          </Badge>
        )}
      </Group>
    </Paper>
  );
}

function KibitzerSettings({ engine }: { engine: Engine }) {
  const { t } = useTranslation();
  const activeTab = useAtomValue(activeTabAtom);
  const [, setEngines] = useAtom(enginesAtom);
  const [settings, setSettings2] = useAtom(
    tabEngineSettingsFamily({
      engineId: engine.id,
      defaultSettings: engine.settings ?? undefined,
      defaultGo: engine.go ?? undefined,
      tab: activeTab ?? "",
    }),
  );

  useEffect(() => {
    if (settings.synced) {
      setSettings2((prev) => ({
        ...prev,
        go: engine.go || prev.go,
        settings: engine.settings || prev.settings,
      }));
    }
  }, [engine.settings, engine.go, settings.synced, setSettings2]);

  const setSettings = useCallback(
    (fn: (prev: Settings) => Settings) => {
      const newSettings = fn(settings);
      setSettings2(newSettings);
      if (newSettings.synced) {
        void setEngines(async (prev) =>
          (await prev).map((item) =>
            item.id === engine.id
              ? { ...item, settings: newSettings.settings, go: newSettings.go }
              : item,
          ),
        );
      }
    },
    [engine.id, settings, setEngines, setSettings2],
  );

  return (
    <Popover position="bottom-end" shadow="md" width={340} withinPortal>
      <Popover.Target>
        <ActionIcon
          variant="subtle"
          size="sm"
          aria-label={t("Kibitzers.EngineSettings", { engine: engine.name })}
          onClick={(event) => event.stopPropagation()}
        >
          <IconSettings size="0.9rem" />
        </ActionIcon>
      </Popover.Target>
      <Popover.Dropdown onClick={(event) => event.stopPropagation()}>
        <EngineSettingsForm
          engine={engine}
          settings={settings}
          setSettings={setSettings}
          remote={engine.type !== "local"}
          gameMode={false}
        />
      </Popover.Dropdown>
    </Popover>
  );
}

export function KibitzersModal({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const [engines, setEngines] = useAtom(enginesAtom);
  const playingIds = useAtomValue(playingEngineIdsAtom);
  const context = useAtomValue(calculationContextAtom);
  const defaultMatrix = useAtomValue(resolvedKibitzerMatrixAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const currentTab = useAtomValue(currentTabAtom);
  const gameState = useAtomValue(currentGameStateAtom);
  const kibitzerRunsHere = currentTab?.type === "play" && gameState === "playing";
  const jotaiStore = getDefaultStore();
  const variant = context.variant;
  const [defaultDismissed, setDefaultDismissed] = useState(false);

  function setEngineEnabled(engine: Engine, enabled: boolean) {
    if (!activeTab || currentTab?.type !== "play") return;
    jotaiStore.set(
      tabEngineSettingsFamily({
        tab: activeTab,
        engineId: engine.id,
        defaultSettings: engine.type === "local" ? (engine.settings ?? []) : undefined,
        defaultGo: engine.go ?? undefined,
      }),
      (prev) => ({ ...prev, enabled }),
    );
  }

  useEffect(() => {
    if (!opened) setDefaultDismissed(false);
  }, [opened]);

  const kibitzers = useMemo(
    () => (engines ?? []).filter((engine) => engine.loaded && !playingIds.has(engine.id)),
    [engines, playingIds],
  );
  const compatibleKibitzers = useMemo(
    () => findCompatibleKibitzers(engines ?? [], playingIds, variant),
    [engines, playingIds, variant],
  );
  const coachKibitzers = useAtomValue(kibitzerEnginesFamily(variant));

  // First default engine for this variant that is installed, not playing and variant-compatible.
  const fallbackKibitzer = useMemo(
    () => findDefaultKibitzer(engines ?? [], playingIds, variant, defaultMatrix),
    [defaultMatrix, engines, playingIds, variant],
  );

  // When nothing is selected, keep the default engine running as kibitzer.
  useEffect(() => {
    if (
      !opened ||
      !kibitzerRunsHere ||
      defaultDismissed ||
      compatibleKibitzers.length > 0 ||
      !fallbackKibitzer ||
      fallbackKibitzer.loaded
    ) {
      return;
    }
    void setEngines(async (prev) =>
      (await prev).map((engine) =>
        engine.id === fallbackKibitzer.id ? { ...engine, loaded: true } : engine,
      ),
    );
    if (activeTab) {
      jotaiStore.set(
        tabEngineSettingsFamily({
          tab: activeTab,
          engineId: fallbackKibitzer.id,
          defaultSettings:
            fallbackKibitzer.type === "local" ? (fallbackKibitzer.settings ?? []) : undefined,
          defaultGo: fallbackKibitzer.go ?? undefined,
        }),
        (prev) => ({ ...prev, enabled: true }),
      );
    }
  }, [
    opened,
    kibitzerRunsHere,
    defaultDismissed,
    compatibleKibitzers.length,
    fallbackKibitzer,
    setEngines,
    activeTab,
    jotaiStore,
  ]);

  function toggleKibitzer(engine: Engine) {
    if (!engineSupportsVariant(engine, variant)) return;
    const enabled = !engine.loaded;
    void setEngines(async (prev) =>
      (await prev).map((item) => (item.id === engine.id ? { ...item, loaded: enabled } : item)),
    );
    setEngineEnabled(engine, enabled);
  }

  function removeAllKibitzers() {
    setDefaultDismissed(true);
    for (const engine of kibitzers) setEngineEnabled(engine, false);
    void setEngines(async (prev) =>
      (await prev).map((engine) =>
        engine.loaded && !playingIds.has(engine.id) ? { ...engine, loaded: false } : engine,
      ),
    );
  }

  // An engine is just a CLI tool: the same binary can run again with its own UCI options.
  const kibitzerInstanceId = (engine: Engine) => `${engine.id}::kibitzer`;

  function addKibitzerInstance(engine: Engine) {
    if (!engineSupportsVariant(engine, variant)) return;
    const id = kibitzerInstanceId(engine);
    if ((engines ?? []).some((item) => item.id === id)) return;
    const instance: Engine = {
      ...engine,
      id,
      name: t("Kibitzers.InstanceName", { engine: engine.name }),
      loaded: true,
    };
    void setEngines(async (prev) => [...(await prev), instance]);
    setEngineEnabled(instance, true);
  }

  function removeKibitzerInstance(engine: Engine) {
    setEngineEnabled(engine, false);
    void setEngines(async (prev) => (await prev).filter((item) => item.id !== engine.id));
  }

  const playing = (engines ?? []).filter((engine) => playingIds.has(engine.id));
  const available = (engines ?? []).filter((engine) => !playingIds.has(engine.id));

  return (
    <Modal opened={opened} onClose={onClose} title={t("Kibitzers.Title")} size="lg" centered>
      <Stack gap="sm">
        <Text size="sm" c="dimmed">
          {t("Kibitzers.Description")}
          {variant
            ? ` ${t("Kibitzers.CurrentVariant", { variant: variantInfo(variant).label })}`
            : ""}
        </Text>

        {compatibleKibitzers.length === 0 && !fallbackKibitzer && coachKibitzers.length === 0 && (
          <Alert
            color="orange"
            icon={<IconAlertTriangle />}
            title={t("Kibitzers.NoKibitzerAvailable")}
          >
            {t("Kibitzers.SelectOrInstall")}
          </Alert>
        )}
        {compatibleKibitzers.length === 0 && fallbackKibitzer && (
          <Alert color="blue" icon={<IconCpu />}>
            {t("Kibitzers.UsingDefault", { engine: fallbackKibitzer.name })}
          </Alert>
        )}
        {compatibleKibitzers.length === 0 && !fallbackKibitzer && coachKibitzers.length > 0 && (
          <Alert color="blue" icon={<IconCpu />}>
            {t("Kibitzers.CoachSecondProcess", { engine: coachKibitzers[0].name })}
          </Alert>
        )}

        <ScrollArea h={320} scrollbars="y">
          <Stack gap="xs">
            {playing.map((engine) => {
              const hasInstance = (engines ?? []).some(
                (item) => item.id === kibitzerInstanceId(engine),
              );
              return (
                <EngineRow
                  key={engine.id}
                  engine={engine}
                  checked
                  disabled
                  playing
                  isDefault={false}
                  variant={variant}
                  onToggle={() => {}}
                  rightSection={
                    <Tooltip
                      label={
                        hasInstance
                          ? t("Kibitzers.InstanceExists")
                          : t("Kibitzers.RunAsKibitzer")
                      }
                    >
                      <ActionIcon
                        variant="subtle"
                        size="sm"
                        disabled={hasInstance}
                        onClick={(event) => {
                          event.stopPropagation();
                          addKibitzerInstance(engine);
                        }}
                      >
                        <IconPlus size="0.9rem" />
                      </ActionIcon>
                    </Tooltip>
                  }
                />
              );
            })}
            {available.map((engine) => (
              <EngineRow
                key={engine.id}
                engine={engine}
                checked={!!engine.loaded}
                disabled={!engineSupportsVariant(engine, variant)}
                playing={false}
                isDefault={engine.id === fallbackKibitzer?.id}
                variant={variant}
                onToggle={() => toggleKibitzer(engine)}
                rightSection={
                  <>
                    {engine.loaded && <KibitzerSettings engine={engine} />}
                    {engine.id.endsWith("::kibitzer") && (
                      <Tooltip label={t("Kibitzers.RemoveInstance")}>
                        <ActionIcon
                          variant="subtle"
                          color="red"
                          size="sm"
                          onClick={(event) => {
                            event.stopPropagation();
                            removeKibitzerInstance(engine);
                          }}
                        >
                          <IconTrash size="0.9rem" />
                        </ActionIcon>
                      </Tooltip>
                    )}
                  </>
                }
              />
            ))}
          </Stack>
        </ScrollArea>

        <Group justify="space-between">
          <Button
            variant="subtle"
            color="red"
            onClick={removeAllKibitzers}
            disabled={kibitzers.length === 0}
          >
            {t("Kibitzers.RemoveAll")}
          </Button>
          <Button onClick={onClose}>{t("Kibitzers.Done")}</Button>
        </Group>
      </Stack>
    </Modal>
  );
}
