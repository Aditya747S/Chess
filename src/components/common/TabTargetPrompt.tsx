import { Button, Group, Modal, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

export interface TabTargetRequest {
  title: string;
  question: string;
  onCurrentTab: () => void | Promise<void>;
  onNewTab: () => void | Promise<void>;
}

/**
 * Asks whether a feature should run in the current tab or in a new one.
 * The request carries both actions, so callers decide what each choice means.
 */
export function TabTargetPrompt({
  request,
  onClose,
}: {
  request: TabTargetRequest | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const run = (action: () => void | Promise<void>) => {
    onClose();
    void action();
  };

  return (
    <Modal
      opened={request !== null}
      onClose={onClose}
      title={request?.title ?? ""}
      size="sm"
      centered
    >
      <Stack gap="md">
        <Text size="sm">{request?.question}</Text>
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
          <Button
            variant="light"
            onClick={() => request && run(request.onCurrentTab)}
          >
            {t("Tab.CurrentTab")}
          </Button>
          <Button onClick={() => request && run(request.onNewTab)}>{t("Tab.NewTab")}</Button>
        </Group>
      </Stack>
    </Modal>
  );
}
