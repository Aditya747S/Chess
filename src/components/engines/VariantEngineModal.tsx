import { Button, Group, Modal, Paper, Stack, Text } from "@mantine/core";
import { IconAlertTriangle, IconCpu, IconDownload } from "@tabler/icons-react";
import { useNavigate } from "@tanstack/react-router";
import type { Engine } from "@/utils/engines";

export function VariantEngineModal({
  opened,
  onClose,
  variantLabel = "Giveaway Chess (Antichess)",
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
  const navigate = useNavigate();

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
            Engine does not support {variantLabel}
          </Text>
        </Group>
      }
    >
      <Stack gap="sm">
        <Text size="xs" c="dimmed" lh={1.5}>
          <b>{rejectedEngineName}</b> only supports standard chess and Chess960. Only variant
          engines such as <b>Fairy-Stockfish</b> support {variantLabel}. Please choose from the
          compatible engines below.
        </Text>

        {compatibleEngines.length > 0 ? (
          <Stack gap="xs">
            <Text size="xs" fw={600}>
              Compatible installed engines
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
                    Use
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
              No compatible variant engine is installed yet. Install <b>Fairy-Stockfish</b> from
              the Engines page (Download tab) to analyze and play {variantLabel} with a full UCI
              engine.
            </Text>
          </Paper>
        )}

        <Group justify="flex-end" gap="xs" pt={4}>
          <Button variant="default" size="xs" radius="xs" onClick={onClose}>
            Cancel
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
            Download Fairy-Stockfish
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
