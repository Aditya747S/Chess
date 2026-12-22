import { Stack, Switch, Text } from "@mantine/core";
import { useAtom } from "jotai";
import { useTranslation } from "react-i18next";
import { defaultKibitzerMatrixAtom, kibitzerSameAsEnginesAtom } from "@/state/atoms";
import { engineSupportsVariant } from "@/utils/engines";
import DefaultEngineSettings from "./DefaultEngineSettings";

export function DefaultKibitzerSettings() {
  const { t } = useTranslation();
  const [sameAsEngines, setSameAsEngines] = useAtom(kibitzerSameAsEnginesAtom);
  return (
    <Stack gap="sm" w="100%">
      <Switch
        checked={sameAsEngines}
        onChange={(event) => setSameAsEngines(event.currentTarget.checked)}
        label={t("Settings.DefaultKibitzer.SameAsEngines")}
        description={t("Settings.DefaultKibitzer.Summary")}
      />
      {sameAsEngines ? (
        <Text size="xs" c="dimmed">
          {t("Settings.DefaultKibitzer.ToggleHint")}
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
