import { Button, Checkbox, Group, Select, SimpleGrid, Stack, Text } from "@mantine/core";
import { useAtom, useAtomValue } from "jotai";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { defaultEngineMatrixAtom, enginesAtom } from "@/state/atoms";
import { GAME_SPEED_KEYS, GAME_SPEEDS } from "@/utils/datasetAnalysis";
import { applyDefaultEngine } from "@/utils/defaultEngines";
import { type Engine } from "@/utils/engines";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import { VARIANTS, variantInfo } from "@/utils/variants";

export function DefaultEngineSettings({
  matrixAtom = defaultEngineMatrixAtom,
  canUse = engineCanPlayVariant,
}: {
  matrixAtom?: typeof defaultEngineMatrixAtom;
  canUse?: (engine: Engine, variant: string) => Promise<boolean>;
} = {}) {
  const { t } = useTranslation();
  const engines = (useAtomValue(enginesAtom) ?? []).filter((e) => e.type === "local");
  const [matrix, setMatrix] = useAtom(matrixAtom);
  const [rowEngines, setRowEngines] = useState<Record<string, string>>({});
  const [fillMessage, setFillMessage] = useState<{
    applied: number;
    skipped: string[];
  } | null>(null);
  const [busy, setBusy] = useState(false);

  const engineData = engines.map((engine) => ({ value: engine.id, label: engine.name }));
  const engineById = useMemo(
    () => new Map(engines.map((engine) => [engine.id, engine])),
    [engines],
  );

  const rowEngine = (variant: string) =>
    rowEngines[variant] ??
    GAME_SPEEDS.map((speed) => matrix[variant]?.[speed.value]).find(Boolean) ??
    "";

  const applyTo = async (engineId: string, targets: string[]) => {
    const engine = engineById.get(engineId);
    if (!engine) return;
    setBusy(true);
    try {
      const applicable: string[] = [];
      const skipped: string[] = [];
      for (const target of targets) {
        if (await canUse(engine, target)) applicable.push(target);
        else skipped.push(variantInfo(target).label);
      }
      if (applicable.length > 0) {
        setMatrix((prev) =>
          applyDefaultEngine(
            prev,
            engineId,
            applicable,
            GAME_SPEEDS.map((speed) => speed.value),
          ),
        );
      }
      setFillMessage({ applied: applicable.length, skipped });
    } finally {
      setBusy(false);
    }
  };

  const fillAllTimeControls = (variant: string) => {
    const engineId = rowEngine(variant);
    if (engineId) void applyTo(engineId, [variant]);
  };

  const fillAllVariantsBelow = (variant: string) => {
    const engineId = rowEngine(variant);
    if (!engineId) return;
    const index = Math.max(
      0,
      VARIANTS.findIndex((item) => item.key === variant),
    );
    void applyTo(
      engineId,
      VARIANTS.slice(index).map((item) => item.key),
    );
  };

  return (
    <Stack gap="sm" w="100%">
      <Group justify="space-between" gap="sm">
        <Text size="xs" c="dimmed" maw={560}>
          {t("Appearance.DefaultEngine.Description")}
        </Text>
        <Button variant="default" size="xs" onClick={() => setMatrix({})}>
          {t("Appearance.DefaultEngine.ClearAll")}
        </Button>
      </Group>

      {fillMessage && (
        <Text size="xs" c={fillMessage.applied > 0 ? "dimmed" : "red"}>
          {fillMessage.applied > 0
            ? t("Appearance.DefaultEngine.Applied", { count: fillMessage.applied })
            : t("Appearance.DefaultEngine.NoVariants")}
          {fillMessage.skipped.length > 0
            ? ` ${t("Appearance.DefaultEngine.Skipped", {
                variants: fillMessage.skipped.join(", "),
              })}`
            : ""}
        </Text>
      )}
      {busy && (
        <Text size="xs" c="dimmed">
          {t("Appearance.DefaultEngine.CheckingSupport")}
        </Text>
      )}

      <Stack gap="md">
        {VARIANTS.map((variant) => {
          const quickEngine = rowEngine(variant.key);
          return (
            <div key={variant.key}>
              <Group justify="space-between" gap="sm" wrap="wrap" mb={6}>
                <Text size="xs" fw={600} title={variant.summary}>
                  {variant.label}
                </Text>
                <Group gap="sm" wrap="wrap">
                  <Select
                    size="xs"
                    w={200}
                    placeholder={
                      engines.length === 0
                        ? t("Appearance.DefaultEngine.NoLocalEngines")
                        : t("Appearance.DefaultEngine.QuickEngine")
                    }
                    data={engineData}
                    value={quickEngine || null}
                    onChange={(engineId) =>
                      setRowEngines((prev) => ({ ...prev, [variant.key]: engineId ?? "" }))
                    }
                    searchable
                    clearable
                  />
                  <Checkbox
                    size="xs"
                    label={t("Appearance.DefaultEngine.AllTimeControls")}
                    checked={false}
                    disabled={!quickEngine || busy}
                    onChange={() => fillAllTimeControls(variant.key)}
                    title={t("Appearance.DefaultEngine.AllTimeControlsHint")}
                  />
                  <Checkbox
                    size="xs"
                    label={t("Appearance.DefaultEngine.AllVariantsBelow")}
                    checked={false}
                    disabled={!quickEngine || busy}
                    onChange={() => fillAllVariantsBelow(variant.key)}
                    title={t("Appearance.DefaultEngine.AllVariantsBelowHint")}
                  />
                </Group>
              </Group>

              <SimpleGrid cols={{ base: 1, sm: 2, md: 5 }} spacing="xs">
                {GAME_SPEEDS.map((speed) => (
                  <Select
                    key={speed.value}
                    size="xs"
                    label={t(GAME_SPEED_KEYS[speed.value])}
                    placeholder="–"
                    data={engineData}
                    value={matrix[variant.key]?.[speed.value] || null}
                    onChange={(engineId) =>
                      setMatrix((prev) => ({
                        ...prev,
                        [variant.key]: {
                          ...prev[variant.key],
                          [speed.value]: engineId ?? "",
                        },
                      }))
                    }
                    searchable
                    clearable
                  />
                ))}
              </SimpleGrid>
            </div>
          );
        })}
      </Stack>
    </Stack>
  );
}

export default DefaultEngineSettings;
