import {
  Button,
  Divider,
  Group,
  Modal,
  Paper,
  SegmentedControl,
  Select,
  Stack,
  Text,
} from "@mantine/core";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Chessground } from "@/chessground/Chessground";
import {
  computeTacticalTargets,
  TACTICAL_CATALOG,
  type TacticalDrillMode,
} from "@/utils/tacticalTraining";

const MODE_DESCRIPTIONS: Record<TacticalDrillMode, string> = {
  attack: "Training.AttackDesc",
  defence: "Training.DefenceDesc",
  check: "Training.CheckDesc",
  mate: "Training.MateDesc",
};

export function TacticalTrainingModal({
  opened,
  initialMode = "attack",
  onClose,
}: {
  opened: boolean;
  initialMode?: TacticalDrillMode;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<TacticalDrillMode>(initialMode);
  const modePositions = useMemo(
    () => TACTICAL_CATALOG.filter((p) => p.modes.includes(mode)),
    [mode],
  );
  const [positionId, setPositionId] = useState(
    () => TACTICAL_CATALOG.find((p) => p.modes.includes(initialMode))?.id ?? TACTICAL_CATALOG[0].id,
  );
  const [selectedSquares, setSelectedSquares] = useState<Set<string>>(new Set());
  const [revealed, setRevealed] = useState(false);

  useEffect(() => {
    setMode(initialMode);
    const firstForMode = TACTICAL_CATALOG.find((p) => p.modes.includes(initialMode));
    if (firstForMode) setPositionId(firstForMode.id);
    setSelectedSquares(new Set());
    setRevealed(false);
  }, [initialMode, opened]);

  const currentPos =
    modePositions.find((p) => p.id === positionId) ?? modePositions[0] ?? TACTICAL_CATALOG[0];

  const targets = useMemo(
    () => computeTacticalTargets(currentPos.fen, mode),
    [currentPos.fen, mode],
  );

  const toggleSquare = (sq: string) => {
    setSelectedSquares((prev) => {
      const next = new Set(prev);
      if (next.has(sq)) next.delete(sq);
      else next.add(sq);
      return next;
    });
  };

  const correctCount = Array.from(selectedSquares).filter((s) =>
    targets.includes(s),
  ).length;
  const wrongCount = Array.from(selectedSquares).filter(
    (s) => !targets.includes(s),
  ).length;

  const autoShapes = useMemo(() => {
    const list: { orig: string; brush: string }[] = [];
    for (const sq of selectedSquares) {
      const isRight = targets.includes(sq);
      list.push({
        orig: sq,
        brush: revealed ? (isRight ? "green" : "red") : "blue",
      });
    }
    if (revealed) {
      for (const sq of targets) {
        if (!selectedSquares.has(sq)) {
          list.push({ orig: sq, brush: "yellow" });
        }
      }
    }
    return list;
  }, [selectedSquares, targets, revealed]);

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={600} size="sm" lts={0.2}>
          {t("Training.TacticalTraining")}
        </Text>
      }
      size={660}
      radius="xs"
      centered
      padding="md"
    >
      <Stack gap="sm">
        <SegmentedControl
          fullWidth
          size="xs"
          radius="xs"
          value={mode}
          onChange={(v) => {
            setMode(v as TacticalDrillMode);
            setSelectedSquares(new Set());
            setRevealed(false);
          }}
          data={[
            { label: t("Training.Attack"), value: "attack" },
            { label: t("Training.Defence"), value: "defence" },
            { label: t("Training.Check"), value: "check" },
            { label: t("Training.MateIn1"), value: "mate" },
          ]}
        />

        <Group align="flex-start" gap="md" wrap="nowrap">
          <div
            style={{
              width: 312,
              height: 312,
              border: "1px solid var(--ui-border)",
              flex: "none",
              overflow: "hidden",
              // 3D piece sprites stand above the board; anchor at the bottom so they fit.
              display: "flex",
              alignItems: "flex-end",
            }}
          >
            <Chessground
              fen={currentPos.fen}
              viewOnly={false}
              coordinates
              drawable={{
                enabled: false,
                visible: true,
                autoShapes: autoShapes as any,
              }}
              events={{
                select: (key) => toggleSquare(key),
              }}
              movable={{ free: false }}
            />
          </div>

          <Paper
            withBorder
            radius="xs"
            style={{
              flex: 1,
              minWidth: 0,
              minHeight: 312,
              display: "flex",
              flexDirection: "column",
              background: "var(--ui-surface)",
            }}
          >
            <div
              style={{
                padding: "6px 10px",
                borderBottom: "1px solid var(--ui-border-subtle)",
                background: "var(--ui-chrome)",
              }}
            >
              <Text size="xs" fw={600}>
                {t("Training.DrillConfiguration")}
              </Text>
            </div>

            <Stack gap="sm" p="sm" style={{ flex: 1 }}>
              <Select
                size="xs"
                radius="xs"
                label={t("Training.Position")}
                value={currentPos.id}
                onChange={(v) => {
                  if (v) {
                    setPositionId(v);
                    setSelectedSquares(new Set());
                    setRevealed(false);
                  }
                }}
                data={modePositions.map((p) => ({ value: p.id, label: p.label }))}
              />

              <Text size="xs" c="dimmed" lh={1.45}>
                {t(MODE_DESCRIPTIONS[mode])}
              </Text>

              <Divider color="var(--ui-border-subtle)" />

              <Group justify="space-between">
                <Text size="xs" c="dimmed">
                  {t("Training.SelectedSquares")}
                </Text>
                <Text size="xs" fw={700} ff="monospace">
                  {selectedSquares.size}
                </Text>
              </Group>
              <Group justify="space-between">
                <Text size="xs" c="dimmed">
                  {t("Training.TargetCount")}
                </Text>
                <Text size="xs" fw={700} ff="monospace">
                  {targets.length}
                </Text>
              </Group>

              {revealed && (
                <>
                  <Divider color="var(--ui-border-subtle)" />
                  <Stack gap={4}>
                    <Text size="xs" fw={600}>
                      {wrongCount > 0
                        ? t("Training.ResultFoundWrong", {
                            correct: correctCount,
                            total: targets.length,
                            wrong: wrongCount,
                          })
                        : t("Training.ResultFound", { correct: correctCount, total: targets.length })}
                    </Text>
                    <Text size="11px" c="dimmed" ff="monospace" style={{ wordBreak: "break-word" }}>
                      {targets.length > 0 ? targets.join(", ") : t("Training.None")}
                    </Text>
                  </Stack>
                </>
              )}

              <Group gap="xs" mt="auto">
                <Button size="xs" radius="xs" flex={1} onClick={() => setRevealed(true)}>
                  {t("Training.CheckAnswers")}
                </Button>
                <Button
                  size="xs"
                  radius="xs"
                  variant="default"
                  onClick={() => {
                    setSelectedSquares(new Set());
                    setRevealed(false);
                  }}
                >
                  {t("Training.Clear")}
                </Button>
              </Group>
            </Stack>
          </Paper>
        </Group>

        <Group justify="flex-end">
          <Button size="xs" radius="xs" variant="default" onClick={onClose}>
            {t("Training.Close")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
