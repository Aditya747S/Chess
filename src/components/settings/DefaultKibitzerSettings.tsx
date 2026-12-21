import { Stack, Switch, Text } from "@mantine/core";
import { useAtom } from "jotai";
import { defaultKibitzerMatrixAtom, kibitzerSameAsEnginesAtom } from "@/state/atoms";
import { engineSupportsVariant } from "@/utils/engines";
import DefaultEngineSettings from "./DefaultEngineSettings";

export function DefaultKibitzerSettings() {
  const [sameAsEngines, setSameAsEngines] = useAtom(kibitzerSameAsEnginesAtom);
  return (
    <Stack gap="sm" w="100%">
      <Switch
        checked={sameAsEngines}
        onChange={(event) => setSameAsEngines(event.currentTarget.checked)}
        label="Same as default engines"
        description="Kibitzers use the default engine chosen for each variant and time control."
      />
      {sameAsEngines ? (
        <Text size="xs" c="dimmed">
          Turn the toggle off to pick separate kibitzer engines per variant and time control.
        </Text>
      ) : (
        <DefaultEngineSettings
          matrixAtom={defaultKibitzerMatrixAtom}
          canUse={async (engine, variant) => engineSupportsVariant(engine, variant)}
        />
      )}
    </Stack>
  );
}

export default DefaultKibitzerSettings;
