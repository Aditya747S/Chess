import { Button, Checkbox, Group, Select, SimpleGrid, Stack, Text } from "@mantine/core";
import { useAtom, useAtomValue } from "jotai";
import { useMemo, useState } from "react";
import { defaultEngineMatrixAtom, enginesAtom } from "@/state/atoms";
import { GAME_SPEEDS } from "@/utils/datasetAnalysis";
import { applyDefaultEngine } from "@/utils/defaultEngines";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import { VARIANTS, variantInfo } from "@/utils/variants";

export function DefaultEngineSettings() {
  const engines = (useAtomValue(enginesAtom) ?? []).filter((e) => e.type === "local");
  const [matrix, setMatrix] = useAtom(defaultEngineMatrixAtom);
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
        if (await engineCanPlayVariant(engine, target)) applicable.push(target);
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
          Pick an engine per variant, then use the checkboxes to fill that row or every row below.
          Variants the engine cannot play are skipped and reported.
        </Text>
        <Button variant="default" size="xs" onClick={() => setMatrix({})}>
          Clear all
        </Button>
      </Group>

      {fillMessage && (
        <Text size="xs" c={fillMessage.applied > 0 ? "dimmed" : "red"}>
          {fillMessage.applied > 0
            ? `Applied to ${fillMessage.applied} variant${fillMessage.applied === 1 ? "" : "s"} across all time controls.`
            : "No variants could use this engine."}
          {fillMessage.skipped.length > 0
            ? ` Skipped ${fillMessage.skipped.join(", ")} because this engine does not support them.`
            : ""}
        </Text>
      )}
      {busy && (
        <Text size="xs" c="dimmed">
          Checking the engine's advertised variant support…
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
                    placeholder={engines.length === 0 ? "No local engines" : "Quick engine"}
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
                    label="All time controls"
                    checked={false}
                    disabled={!quickEngine || busy}
                    onChange={() => fillAllTimeControls(variant.key)}
                    title="Apply the quick engine to every time control in this variant"
                  />
                  <Checkbox
                    size="xs"
                    label="All variants below"
                    checked={false}
                    disabled={!quickEngine || busy}
                    onChange={() => fillAllVariantsBelow(variant.key)}
                    title="Apply the quick engine to this and every variant below, for all time controls"
                  />
                </Group>
              </Group>

              <SimpleGrid cols={{ base: 1, sm: 2, md: 5 }} spacing="xs">
                {GAME_SPEEDS.map((speed) => (
                  <Select
                    key={speed.value}
                    size="xs"
                    label={speed.label}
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
