import { Button, Group, Modal, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** Small setup popup: asks before a training window is opened as a new tab. */
export function OpenInTabConfirm({
  opened,
  target,
  onCancel,
  onOpen,
}: {
  opened: boolean;
  target: string;
  onCancel: () => void;
  onOpen: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal opened={opened} onClose={onCancel} title={target} size={420} radius="xs" centered>
      <Text size="sm">
        {t("Workbench.OpenInNewTabQuestion", {
          target,
          defaultValue: "Open {{target}} in a new tab?",
        })}
      </Text>
      <Group justify="flex-end" gap="xs" mt="md">
        <Button variant="default" size="xs" radius="xs" onClick={onCancel}>
          {t("Common.Cancel")}
        </Button>
        <Button size="xs" radius="xs" onClick={onOpen}>
          {t("Common.Open")}
        </Button>
      </Group>
    </Modal>
  );
}
