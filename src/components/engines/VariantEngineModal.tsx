import { Button, Group, Modal, Paper, Stack, Text } from "@mantine/core";
import { IconAlertTriangle, IconCpu, IconDownload } from "@tabler/icons-react";
import { useNavigate } from "@tanstack/react-router";
import { Trans, useTranslation } from "react-i18next";
import type { Engine } from "@/utils/engines";

export function VariantEngineModal({
  opened,
  onClose,
  variantLabel,
  rejectedEngineName,
  compatibleEngines,
  onSelectEngine,
}: {
  opened: boolean;
  onClose: () => void;
  variantLabel?: string;
  rejectedEngineName: string;
  compatibleEngines: Engine[];
  onSelectEngine: (engine: Engine) => void;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const variantName = variantLabel ?? t("VariantEngine.DefaultVariant");

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      centered
      size={460}
      radius="xs"
      title={
        <Group gap="xs">
          <IconAlertTriangle size={16} color="var(--mantine-color-orange-6)" />
          <Text fw={600} size="sm">
            {t("VariantEngine.UnsupportedTitle", { variant: variantName })}
          </Text>
        </Group>
      }
    >
      <Stack gap="sm">
        <Text size="xs" c="dimmed" lh={1.5}>
          <Trans
            i18nKey="VariantEngine.UnsupportedDescription"
            values={{ engine: rejectedEngineName, variant: variantName }}
            components={{ b: <b /> }}
          />
        </Text>

        {compatibleEngines.length > 0 ? (
          <Stack gap="xs">
            <Text size="xs" fw={600}>
              {t("VariantEngine.CompatibleEngines")}
            </Text>
            {compatibleEngines.map((engine) => (
              <Paper key={engine.id} withBorder p="xs" radius="xs">
                <Group justify="space-between" wrap="nowrap">
                  <Group gap="xs" wrap="nowrap" style={{ minWidth: 0 }}>
                    <IconCpu size={16} />
                    <Text size="xs" fw={600} truncate>
                      {engine.name}
                    </Text>
                  </Group>
                  <Button
                    size="compact-xs"
                    onClick={() => {
                      onSelectEngine(engine);
                      onClose();
                    }}
                  >
                    {t("VariantEngine.Use")}
                  </Button>
                </Group>
              </Paper>
            ))}
          </Stack>
        ) : (
          <Paper
            withBorder
            p="sm"
            radius="xs"
            style={{ background: "var(--ui-surface-subtle)" }}
          >
            <Text size="xs" c="dimmed" lh={1.45}>
              <Trans
                i18nKey="VariantEngine.NoneInstalled"
                values={{ variant: variantName }}
                components={{ b: <b /> }}
              />
            </Text>
          </Paper>
        )}

        <Group justify="flex-end" gap="xs" pt={4}>
          <Button variant="default" size="xs" radius="xs" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
          <Button
            size="xs"
            radius="xs"
            leftSection={<IconDownload size={14} />}
            onClick={() => {
              onClose();
              void navigate({ to: "/engines" });
            }}
          >
            {t("VariantEngine.DownloadFairyStockfish")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
