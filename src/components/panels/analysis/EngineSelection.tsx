import { Center, Checkbox, Group, Paper, ScrollArea, Stack, Text } from "@mantine/core";
import { IconCloud, IconCpu } from "@tabler/icons-react";
import { Link } from "@tanstack/react-router";
import { useAtom, useAtomValue } from "jotai";
import { memo, useContext, useMemo, useState } from "react";
import { Trans } from "react-i18next";
import { useStore } from "zustand";
import LocalImage from "@/components/common/LocalImage";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { VariantEngineModal } from "@/components/engines/VariantEngineModal";
import { activeTabAtom, enginesAtom } from "@/state/atoms";
import { type Engine, engineSupportsVariant, stopEngine } from "@/utils/engines";
import { rulesFromVariant, variantInfo } from "@/utils/variants";

function EngineBox({ engine, toggleEnabled }: { engine: Engine; toggleEnabled: () => void }) {
  const activeTab = useAtomValue(activeTabAtom);

  return (
    <Paper
      withBorder
      p="sm"
      w="100%"
      h="3rem"
      onClick={() => {
        if (engine.loaded && engine.type === "local") {
          stopEngine(engine, activeTab!);
        }
        toggleEnabled();
      }}
      style={{ cursor: "pointer" }}
    >
      <Group wrap="nowrap">
        <Checkbox checked={!!engine.loaded} onChange={() => {}} />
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
          {engines.map((engine) => (
            <EngineBox
              key={engine.id}
              engine={engine}
              toggleEnabled={() => {
                if (!engine.loaded && isVariantPosition && !engineSupportsVariant(engine, variant)) {
                  setRejectedEngine(engine);
                  return;
                }
                setEngines(async (prev) =>
                  (await prev).map((e) => (e.id === engine.id ? { ...e, loaded: !e.loaded } : e)),
                );
              }}
            />
          ))}
        </Stack>
      </ScrollArea>
    </>
  );
}

export default memo(EngineSelection);
