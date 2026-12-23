import { Button, Group, List, Modal, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/**
 * Small explainer shown before a training starts. The training itself runs in
 * a tab, so this popup only describes it and offers the start button.
 */
export function TrainingIntroModal({
  opened,
  title,
  description,
  points = [],
  onStart,
  onClose,
}: {
  opened: boolean;
  title: string;
  description: string;
  points?: string[];
  onStart: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={600} size="sm" lts={0.2}>
          {title}
        </Text>
      }
      size={520}
      radius="xs"
      centered
      padding="md"
    >
      <Stack gap="sm">
        <Text size="xs" lh={1.5}>
          {description}
        </Text>
        {points.length > 0 && (
          <List size="xs" spacing={4} withPadding>
            {points.map((point) => (
              <List.Item key={point}>{point}</List.Item>
            ))}
          </List>
        )}
        <Text size="11px" c="dimmed">
          {t("Training.RunsInNewTab", { defaultValue: "Runs in a new tab." })}
        </Text>
        <Group justify="flex-end">
          <Button size="xs" radius="xs" variant="default" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
          <Button
            size="xs"
            radius="xs"
            onClick={() => {
              onStart();
              onClose();
            }}
          >
            {t("Training.StartTraining", { defaultValue: "Start training" })}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
