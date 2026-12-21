import {
  Button,
  Checkbox,
  Group,
  Modal,
  Paper,
  ScrollArea,
  Stack,
  Text,
  UnstyledButton,
} from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Chessground } from "@/chessground/Chessground";
import {
  ENDGAME_CATALOG,
  ENDGAME_CATEGORY_KEYS,
  ENDGAME_CATEGORY_SHORT_KEYS,
  ENDGAME_DESCRIPTION_KEYS,
  ENDGAME_GOAL_KEYS,
  ENDGAME_TITLE_KEYS,
  type EndgameEntry,
} from "@/data/endgames";

export function EndgameTrainingModal({
  opened,
  onClose,
  onStart,
}: {
  opened: boolean;
  onClose: () => void;
  onStart: (entry: EndgameEntry, changeSides: boolean) => void;
}) {
  const { t } = useTranslation();
  const [selectedId, setSelectedId] = useState(ENDGAME_CATALOG[0].id);
  const [changeSides, setChangeSides] = useState(false);

  const selected =
    ENDGAME_CATALOG.find((e) => e.id === selectedId) ?? ENDGAME_CATALOG[0];

  const handleConfirm = () => {
    onStart(selected, changeSides);
    onClose();
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={600} size="sm" lts={0.2}>
          {t("Training.EndgameTraining")}
        </Text>
      }
      size={720}
      radius="xs"
      centered
      padding="md"
    >
      <Stack gap="sm">
        <Group align="stretch" gap="md" wrap="nowrap">
          <Paper
            withBorder
            radius="xs"
            style={{
              flex: 1,
              minWidth: 0,
              display: "flex",
              flexDirection: "column",
              overflow: "hidden",
              background: "var(--ui-surface)",
            }}
          >
            <div
              style={{
                padding: "6px 10px",
                borderBottom: "1px solid var(--ui-border-subtle)",
                background: "var(--ui-chrome)",
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <Text size="xs" fw={600}>
                {t("Training.EndgameCatalog")}
              </Text>
              <Text size="11px" c="dimmed" ff="monospace">
                {t("Training.Positions", { count: ENDGAME_CATALOG.length })}
              </Text>
            </div>
            <ScrollArea h={336} offsetScrollbars scrollbarSize={6}>
              <Stack gap={0}>
                {ENDGAME_CATALOG.map((item) => {
                  const active = item.id === selected.id;
                  return (
                    <UnstyledButton
                      key={item.id}
                      onClick={() => setSelectedId(item.id)}
                      onDoubleClick={handleConfirm}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                        width: "100%",
                        padding: "7px 10px",
                        borderBottom: "1px solid var(--ui-border-subtle)",
                        fontSize: 12.5,
                        fontWeight: active ? 600 : 400,
                        background: active ? "var(--ui-accent-soft)" : "transparent",
                        color: active ? "var(--ui-accent-ink)" : "var(--ui-ink)",
                      }}
                    >
                      <span
                        style={{
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {t(ENDGAME_TITLE_KEYS[item.id] ?? item.title)}
                      </span>
                      <span
                        style={{
                          fontSize: 10.5,
                          fontFamily: "var(--ui-mono)",
                          color: active ? "var(--ui-accent-ink)" : "var(--ui-ink-muted)",
                          flex: "none",
                        }}
                      >
                        {t(ENDGAME_CATEGORY_SHORT_KEYS[item.category])}
                      </span>
                    </UnstyledButton>
                  );
                })}
              </Stack>
            </ScrollArea>
          </Paper>

          <Stack gap="xs" w={268} style={{ flex: "none" }}>
            <div
              style={{
                width: 268,
                height: 268,
                overflow: "hidden",
                border: "1px solid var(--ui-border)",
                // 3D piece sprites stand above the board; anchor at the bottom so they fit.
                display: "flex",
                alignItems: "flex-end",
              }}
            >
              <Chessground
                fen={selected.fen}
                orientation={changeSides ? "black" : "white"}
                viewOnly
                coordinates={false}
                animation={{ enabled: false }}
              />
            </div>

            <Paper
              withBorder
              radius="xs"
              p="xs"
              style={{ background: "var(--ui-surface-subtle)" }}
            >
              <Group justify="space-between" mb={2} wrap="nowrap">
                <Text size="xs" fw={600} truncate>
                  {t(ENDGAME_TITLE_KEYS[selected.id] ?? selected.title)}
                </Text>
                <Text size="10.5px" c="dimmed" ff="monospace" style={{ flex: "none" }}>
                  {t(ENDGAME_CATEGORY_KEYS[selected.category])}
                </Text>
              </Group>
              <Text size="11px" c="dimmed" mb={4} lh={1.4}>
                {t(ENDGAME_DESCRIPTION_KEYS[selected.id] ?? selected.description)}
              </Text>
              <Text size="11px" fw={600}>
                {t("Training.Goal", {
                  goal: t(ENDGAME_GOAL_KEYS[selected.id] ?? selected.goal),
                })}
              </Text>
            </Paper>
          </Stack>
        </Group>

        <Group justify="space-between" align="center" pt={2}>
          <Checkbox
            size="xs"
            radius="xs"
            label={t("Training.ChangeSides")}
            checked={changeSides}
            onChange={(e) => setChangeSides(e.currentTarget.checked)}
          />
          <Group gap="xs">
            <Button variant="default" size="xs" radius="xs" onClick={onClose}>
              {t("Common.Cancel")}
            </Button>
            <Button size="xs" radius="xs" onClick={handleConfirm}>
              {t("Training.StartDrill")}
            </Button>
          </Group>
        </Group>
      </Stack>
    </Modal>
  );
}
