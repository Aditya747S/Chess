import {
  Button,
  Checkbox,
  Group,
  Loader,
  Modal,
  Paper,
  ScrollArea,
  SegmentedControl,
  Stack,
  Text,
  UnstyledButton,
} from "@mantine/core";
import { isNormal, parseSquare } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { makeFen } from "chessops/fen";
import { useAtom } from "jotai";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type GaviotaProbe } from "@/bindings/generated";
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
import { positionFromFen } from "@/utils/chessops";
import {
  createHalfMate,
  expectedHalfMateMove,
  halfMateHint,
  halfMateKey,
  type HalfMateEntry,
  type HalfMateState,
  isHalfMateUserTurn,
  parseMateList,
  playHalfMateMove,
  recordHalfMateAttempt,
} from "@/utils/gameDerivedTraining";
import { halfMateProgressAtom } from "@/state/gameDerivedTraining";
import {
  beginMateBlock,
  buildMateLevels,
  buildMateLine,
  completeMateBlock,
  emptyMateCourseProgress,
  firstUnpassedBlock,
  formatMateLine,
  loadMateCourseProgress,
  mateEntriesFromFns,
  recordMateError,
  saveMateCourseProgress,
  type MateCourseProgress,
  type MateLevel,
  type MateLineStep,
} from "@/utils/mateCourse";
import { parseEndingsIni, type IniEndingEntry } from "@/utils/trainingFormats";
import {
  TrainingBoard,
  TrainingListSection,
  TrainingSection,
  TrainingTag,
  TrainingTabLayout,
} from "./TrainingTabLayout";

type MateStartConfig = {
  levelId?: string;
  blockIndex?: number;
  levelIndex?: number;
  positionIndex?: number;
};

type MateStart = (kind: "mateCourse" | "mateHalf", config: MateStartConfig) => void;

export function EndgameTrainingModal({
  opened,
  onClose,
  onStart,
  onStartMate,
}: {
  opened: boolean;
  onClose: () => void;
  onStart: (entry: EndgameEntry, changeSides: boolean) => void;
  onStartMate?: MateStart;
}) {
  const { t } = useTranslation();
  const [section, setSection] = useState<"catalog" | "mate" | "mateHalf">("catalog");
  const [selectedId, setSelectedId] = useState(ENDGAME_CATALOG[0].id);
  const [changeSides, setChangeSides] = useState(false);
  const [tablebase, setTablebase] = useState<GaviotaProbe | null>(null);

  const selected = ENDGAME_CATALOG.find((e) => e.id === selectedId) ?? ENDGAME_CATALOG[0];

  useEffect(() => {
    setTablebase(null);
    if (!opened || section !== "catalog") return;
    const pieceCount = (selected.fen.split(" ")[0].match(/[a-zA-Z]/g) ?? []).length;
    if (pieceCount > 5) return;
    let cancelled = false;
    commands
      .probeGaviota(selected.fen)
      .then((result) => {
        if (!cancelled && result.status === "ok") setTablebase(result.data);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [selected.fen, section, opened]);

  const tablebaseShapes =
    tablebase?.best_move && tablebase.best_move.length >= 4
      ? [
          {
            orig: tablebase.best_move.slice(0, 2),
            dest: tablebase.best_move.slice(2, 4),
            brush: "green",
          },
        ]
      : [];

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
        <SegmentedControl
          fullWidth
          size="xs"
          radius="xs"
          value={section}
          onChange={(value) => setSection(value as "catalog" | "mate" | "mateHalf")}
          data={[
            { label: t("Training.Catalog"), value: "catalog" },
            { label: t("Training.MateCourse"), value: "mate" },
            { label: t("Training.MateIn1Half"), value: "mateHalf" },
          ]}
        />

        {section === "catalog" ? (
          <>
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
                    drawable={{ enabled: false, visible: true, autoShapes: tablebaseShapes as any }}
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
                  {tablebase && (
                    <Group gap={8} mt={4} wrap="nowrap">
                      <Text size="10.5px" fw={600} ff="monospace" c="teal">
                        {t("Training.Tablebase", { defaultValue: "Tablebase" })}:{" "}
                        {t(
                          tablebase.outcome === "win"
                            ? "Training.TablebaseWin"
                            : tablebase.outcome === "loss"
                              ? "Training.TablebaseLoss"
                              : tablebase.outcome === "draw"
                                ? "Training.TablebaseDraw"
                                : "Training.TablebaseUnknown",
                          {
                            defaultValue:
                              tablebase.outcome === "win"
                                ? "Win"
                                : tablebase.outcome === "loss"
                                  ? "Loss"
                                  : tablebase.outcome === "draw"
                                    ? "Draw"
                                    : "Unknown",
                          },
                        )}
                        {tablebase.dtm != null &&
                          ` ${t("Training.TablebaseInPlies", {
                            plies: tablebase.dtm,
                            defaultValue: "in {{plies}} plies",
                          })}`}
                      </Text>
                      {tablebase.best_move && (
                        <Text size="10.5px" c="dimmed" ff="monospace">
                          {t("Training.TablebaseBestMove", { defaultValue: "Best" })}:{" "}
                          {tablebase.best_move}
                        </Text>
                      )}
                    </Group>
                  )}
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
          </>
        ) : section === "mate" ? (
          <MateCoursePanel onClose={onClose} onStartMate={onStartMate} />
        ) : (
          <HalfMatePanel onClose={onClose} onStartMate={onStartMate} />
        )}
      </Stack>
    </Modal>
  );
}

interface MateSession {
  levelId: string;
  blockIndex: number;
  positionIndex: number;
  entry: IniEndingEntry;
  line: MateLineStep[];
  ply: number;
  fen: string;
  orientation: "white" | "black";
  errors: number;
  startedAt: number;
  elapsedMs: number | null;
  positionDone: boolean;
  blockDone: boolean;
  passed: boolean;
  message: string | null;
  helpLine: string | null;
  boardKey: number;
}

let mateLevelsCache: MateLevel[] | null = null;

function formatDuration(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return minutes > 0 ? `${minutes}:${String(seconds).padStart(2, "0")}` : `${seconds}s`;
}

export function MateCoursePanel({
  onClose,
  initial,
  onStartMate,
  tabbed = false,
}: {
  onClose?: () => void;
  initial?: { levelId: string; blockIndex: number };
  onStartMate?: MateStart;
  /** Render as a full training tab (board + rail) instead of modal content. */
  tabbed?: boolean;
}) {
  const { t } = useTranslation();
  const [levels, setLevels] = useState<MateLevel[] | null>(mateLevelsCache);
  const [loadFailed, setLoadFailed] = useState(false);
  const [progress, setProgress] = useState<MateCourseProgress | null>(null);
  const [levelIndex, setLevelIndex] = useState(0);
  const [session, setSession] = useState<MateSession | null>(null);
  const [, setTick] = useState(0);

  useEffect(() => {
    if (levels) return;
    let cancelled = false;
    const readText = (url: string) =>
      fetch(url).then((response) => {
        if (!response.ok) throw new Error(`${response.status} ${url}`);
        return response.text();
      });
    Promise.all([
      readText("/training/endingsM.ini"),
      // Long mates only exist as tactic collections; the course continues with them.
      readText("/training/library/Trainings/Checkmates in GM games/Mate in 8.fns").catch(() => ""),
      readText("/training/library/Trainings/Checkmates in GM games/Mate in 9.fns").catch(() => ""),
    ])
      .then(([iniText, mate8, mate9]) => {
        if (cancelled) return;
        const entries = parseEndingsIni(iniText);
        entries.push(...mateEntriesFromFns(mate8, "M8"), ...mateEntriesFromFns(mate9, "M9"));
        const built = buildMateLevels(entries);
        mateLevelsCache = built;
        setLevels(built);
      })
      .catch(() => {
        if (!cancelled) setLoadFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [levels]);

  useEffect(() => {
    if (!levels) return;
    const storage = typeof localStorage === "undefined" ? null : localStorage;
    setProgress(
      storage ? loadMateCourseProgress(storage, levels) : emptyMateCourseProgress(levels),
    );
  }, [levels]);

  useEffect(() => {
    if (!progress || !levels || typeof localStorage === "undefined") return;
    saveMateCourseProgress(localStorage, progress);
  }, [progress, levels]);

  useEffect(() => {
    if (!session || session.blockDone) return;
    const timer = window.setInterval(() => setTick((tick) => tick + 1), 500);
    return () => window.clearInterval(timer);
  }, [session?.blockDone, session?.startedAt]);

  const startBlock = (levelId: string, blockIndex: number) => {
    if (!levels) return;
    const level = levels.find((item) => item.id === levelId);
    const entry = level?.blocks[blockIndex]?.[0];
    if (!level || !entry) return;
    setProgress((current) => (current ? beginMateBlock(current, levelId, blockIndex) : current));
    const pos = positionFromFen(entry.fen)[0];
    setSession({
      levelId,
      blockIndex,
      positionIndex: 0,
      entry,
      line: buildMateLine(entry),
      ply: 0,
      fen: entry.fen,
      orientation: pos?.turn ?? "white",
      errors: 0,
      startedAt: Date.now(),
      elapsedMs: null,
      positionDone: false,
      blockDone: false,
      passed: false,
      message: null,
      helpLine: null,
      boardKey: 0,
    });
  };

  const openBlock = (levelId: string, blockIndex: number) => {
    if (onStartMate) {
      onStartMate("mateCourse", { levelId, blockIndex });
    } else {
      startBlock(levelId, blockIndex);
    }
  };

  // Start a block opened from a training tab exactly once, after its data and progress load.
  const autoStarted = useRef(false);
  useEffect(() => {
    if (!initial || autoStarted.current || !levels || !progress) return;
    const index = levels.findIndex((item) => item.id === initial.levelId);
    if (index < 0 || !levels[index].blocks[initial.blockIndex]) return;
    autoStarted.current = true;
    setLevelIndex(index);
    startBlock(initial.levelId, initial.blockIndex);
  }, [initial, levels, progress]);

  const handleMove = (orig: string, dest: string) => {
    if (!session || session.positionDone || session.blockDone) return;
    const expected = session.line[session.ply];
    if (!expected) return;
    const from = parseSquare(orig);
    const to = parseSquare(dest);
    if (
      !isNormal(expected.move) ||
      from === undefined ||
      to === undefined ||
      expected.move.from !== from ||
      expected.move.to !== to
    ) {
      setProgress((current) =>
        current ? recordMateError(current, session.levelId, session.blockIndex) : current,
      );
      setSession({
        ...session,
        errors: session.errors + 1,
        ply: 0,
        fen: session.entry.fen,
        positionDone: false,
        message: t("Training.WrongMoveRepeat"),
        helpLine: null,
        boardKey: session.boardKey + 1,
      });
      return;
    }

    const pos = positionFromFen(session.fen)[0];
    if (!pos) return;
    const nextPos = pos.clone();
    nextPos.play(expected.move);
    let ply = session.ply + 1;
    if (ply < session.line.length) {
      nextPos.play(session.line[ply].move);
      ply += 1;
    }
    const positionDone = ply >= session.line.length;
    setSession({
      ...session,
      fen: makeFen(nextPos.toSetup()),
      ply,
      positionDone,
      message: positionDone ? t("Training.PositionSolved") : null,
      helpLine: null,
    });
  };

  const nextPosition = () => {
    if (!session || !levels || !progress) return;
    const level = levels.find((item) => item.id === session.levelId);
    const block = level?.blocks[session.blockIndex];
    if (!block) return;
    const nextIndex = session.positionIndex + 1;
    if (nextIndex >= block.length) {
      const elapsedMs = Date.now() - session.startedAt;
      const result = completeMateBlock(progress, session.levelId, session.blockIndex, elapsedMs);
      setProgress(result.progress);
      setSession({
        ...session,
        blockDone: true,
        passed: result.passed,
        elapsedMs,
        message: result.passed ? t("Training.BlockPassed") : t("Training.BlockFailed"),
      });
      return;
    }
    const entry = block[nextIndex];
    const pos = positionFromFen(entry.fen)[0];
    setSession({
      ...session,
      positionIndex: nextIndex,
      entry,
      line: buildMateLine(entry),
      ply: 0,
      fen: entry.fen,
      orientation: pos?.turn ?? session.orientation,
      positionDone: false,
      message: null,
      helpLine: null,
      boardKey: session.boardKey + 1,
    });
  };

  const nextBlock = () => {
    if (!session || !levels) return;
    const level = levels.find((item) => item.id === session.levelId);
    if (!level) return;
    if (session.blockIndex + 1 < level.blocks.length) {
      startBlock(level.id, session.blockIndex + 1);
      return;
    }
    const nextLevelIndex = levels.findIndex((item) => item.id === level.id) + 1;
    if (nextLevelIndex < levels.length) {
      setLevelIndex(nextLevelIndex);
      startBlock(levels[nextLevelIndex].id, 0);
    } else {
      setSession(null);
    }
  };

  const showHelp = () => {
    if (!session) return;
    setProgress((current) =>
      current ? recordMateError(current, session.levelId, session.blockIndex) : current,
    );
    setSession({
      ...session,
      errors: session.errors + 1,
      helpLine: formatMateLine(session.entry),
      message: t("Training.HelpAddsError"),
    });
  };

  if (loadFailed) {
    return (
      <Text size="sm" c="red">
        {t("Training.MateCourseLoadFailed")}
      </Text>
    );
  }
  if (!levels || !progress) {
    return (
      <Group justify="center" py="xl">
        <Loader size="sm" />
      </Group>
    );
  }
  if (levels.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("Training.NoMatePositions")}
      </Text>
    );
  }

  const level = levels[levelIndex] ?? levels[0];
  const sessionPos = session ? positionFromFen(session.fen)[0] : null;
  const elapsed = session ? (session.elapsedMs ?? Date.now() - session.startedAt) : 0;
  const blockRecord = session ? progress.blocks[session.levelId]?.[session.blockIndex] : null;
  const nextUnpassed = firstUnpassedBlock(progress, level.id);
  const startTarget = session?.blockIndex ?? (nextUnpassed >= 0 ? nextUnpassed : 0);

  const boardNode = (
    <TrainingBoard>
      {session ? (
        <Chessground
          key={session.boardKey}
          fen={session.fen}
          orientation={session.orientation}
          coordinates={tabbed}
          animation={{ enabled: false }}
          turnColor={sessionPos?.turn ?? "white"}
          check={sessionPos?.isCheck() ?? false}
          movable={{
            free: false,
            color:
              session.positionDone || session.blockDone ? undefined : (sessionPos?.turn ?? "white"),
            dests:
              session.positionDone || session.blockDone || !sessionPos
                ? undefined
                : chessgroundDests(sessionPos),
            events: {
              after: (orig, dest) => handleMove(orig, dest),
            },
          }}
        />
      ) : (
        <Stack align="center" justify="center" w="100%" h="100%" gap={4}>
          <Text size="xs" c="dimmed">
            {t("Training.SelectBlock")}
          </Text>
        </Stack>
      )}
    </TrainingBoard>
  );

  const levelButtons = (
    <Group gap={4}>
      {levels.map((item, index) => (
        <Button
          key={item.id}
          size="compact-xs"
          radius="xs"
          variant={index === levelIndex ? "filled" : "default"}
          onClick={() => {
            setLevelIndex(index);
            setSession(null);
          }}
        >
          {item.id}
        </Button>
      ))}
    </Group>
  );

  const blockRows = level.blocks.map((block, index) => {
    const record = progress.blocks[level.id]?.[index];
    const active = session?.levelId === level.id && session.blockIndex === index;
    return (
      <UnstyledButton
        key={index}
        onClick={() => openBlock(level.id, index)}
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
          width: "100%",
          padding: "7px 10px",
          borderBottom: "1px solid var(--ui-border-subtle)",
          fontSize: 12.5,
          background: active ? "var(--ui-accent-soft)" : "transparent",
          color: active ? "var(--ui-accent-ink)" : "var(--ui-ink)",
        }}
      >
        <span>
          {t("Training.BlockLabel", { index: index + 1 })}
          {" · "}
          {t("Training.Positions", { count: block.length })}
        </span>
        <span
          style={{
            fontSize: 10.5,
            fontFamily: "var(--ui-mono)",
            color: active ? "var(--ui-accent-ink)" : "var(--ui-ink-muted)",
            flex: "none",
          }}
        >
          {record?.passed ? "✓ " : ""}
          {record?.errors ? `${record.errors}✗ ` : ""}
          {record?.bestTimeMs ? formatDuration(record.bestTimeMs) : ""}
        </span>
      </UnstyledButton>
    );
  });

  const statusBody = session ? (
    <Stack gap={4}>
      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" fw={600} truncate>
          {t("Training.PositionOf", {
            index: session.positionIndex + 1,
            total:
              levels.find((item) => item.id === session.levelId)?.blocks[session.blockIndex]
                ?.length ?? 0,
          })}
        </Text>
        <Text size="10.5px" c="dimmed" ff="monospace" style={{ flex: "none" }}>
          {formatDuration(elapsed)}
        </Text>
      </Group>
      <Group justify="space-between">
        <Text size="11px" c="dimmed">
          {t("Training.Errors")}
        </Text>
        <Text size="11px" fw={600} ff="monospace">
          {session.errors}
          {blockRecord?.passed ? " ✓" : ""}
        </Text>
      </Group>
      {session.message && (
        <Text size="11px" fw={600} lh={1.3}>
          {session.message}
        </Text>
      )}
      {session.helpLine && (
        <Text size="10.5px" c="dimmed" ff="monospace" lh={1.35} style={{ wordBreak: "break-word" }}>
          {session.helpLine}
        </Text>
      )}
      <Group gap={4} mt={2}>
        {!session.blockDone && !session.positionDone && (
          <Button size="compact-xs" radius="xs" variant="default" onClick={showHelp}>
            {t("Training.Help")}
          </Button>
        )}
        {session.positionDone && !session.blockDone && (
          <Button size="compact-xs" radius="xs" onClick={nextPosition}>
            {t("Training.NextPosition")}
          </Button>
        )}
        {session.blockDone && (
          <Button
            size="compact-xs"
            radius="xs"
            onClick={
              session.passed ? nextBlock : () => startBlock(session.levelId, session.blockIndex)
            }
          >
            {session.passed ? t("Training.NextBlock") : t("Training.RetryBlock")}
          </Button>
        )}
        <Button
          size="compact-xs"
          radius="xs"
          variant="default"
          onClick={() => startBlock(session.levelId, session.blockIndex)}
        >
          {t("Training.RestartBlock")}
        </Button>
        <Button size="compact-xs" radius="xs" variant="subtle" onClick={() => setSession(null)}>
          {t("Training.Close")}
        </Button>
      </Group>
    </Stack>
  ) : (
    <Text size="11px" c="dimmed" lh={1.4}>
      {t("Training.MateCourseHint")}
    </Text>
  );

  const footer = (
    <Group justify="space-between" align="center" pt={2}>
      <Text size="xs" c="dimmed">
        {t("Training.MateCourse")} · {level.id}
      </Text>
      <Group gap="xs">
        {onClose && (
          <Button variant="default" size="xs" radius="xs" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
        )}
        <Button
          size="xs"
          radius="xs"
          disabled={level.blocks.length === 0}
          onClick={() => openBlock(level.id, level.blocks[startTarget] ? startTarget : 0)}
        >
          {t("Training.StartDrill")}
        </Button>
      </Group>
    </Group>
  );

  if (tabbed) {
    return (
      <TrainingTabLayout board={boardNode}>
        <div style={{ flex: "none" }}>
          <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
            {statusBody}
          </TrainingSection>
          {footer}
        </div>
        <TrainingListSection
          title={t("Training.MateCourse")}
          action={<TrainingTag>{level.id}</TrainingTag>}
          toolbar={levelButtons}
        >
          {blockRows}
        </TrainingListSection>
      </TrainingTabLayout>
    );
  }

  return (
    <>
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
            }}
          >
            <Text size="xs" fw={600}>
              {t("Training.MateCourse")}
            </Text>
          </div>
          <Stack gap="xs" p="xs">
            {levelButtons}
            <ScrollArea h={296} offsetScrollbars scrollbarSize={6}>
              <Stack gap={0}>{blockRows}</Stack>
            </ScrollArea>
          </Stack>
        </Paper>

        <Stack gap="xs" w={268} style={{ flex: "none" }}>
          <div
            style={{
              width: 268,
              height: 268,
              overflow: "hidden",
              border: "1px solid var(--ui-border)",
              display: "flex",
              alignItems: "flex-end",
            }}
          >
            {boardNode}
          </div>

          <Paper withBorder radius="xs" p="xs" style={{ background: "var(--ui-surface-subtle)" }}>
            {statusBody}
          </Paper>
        </Stack>
      </Group>

      {footer}
    </>
  );
}

// -------------------------------------------------------------- mate in 1½

const HALF_MATE_URLS = [
  "/training/mate/mate1.lst",
  "/training/mate/mate2.lst",
  "/training/mate/mate3.lst",
  "/training/mate/mate4.lst",
];

let halfMateListsCache: HalfMateEntry[][] | null = null;

interface HalfMateSession {
  index: number;
  entry: HalfMateEntry;
  state: HalfMateState;
  startedAt: number;
}

export function HalfMatePanel({
  onClose,
  initial,
  onStartMate,
  tabbed = false,
}: {
  onClose?: () => void;
  initial?: { levelIndex: number; positionIndex?: number };
  onStartMate?: MateStart;
  /** Render as a full training tab (board + rail) instead of modal content. */
  tabbed?: boolean;
}) {
  const { t } = useTranslation();
  const [progress, setProgress] = useAtom(halfMateProgressAtom);
  const [lists, setLists] = useState<HalfMateEntry[][] | null>(halfMateListsCache);
  const [loadFailed, setLoadFailed] = useState(false);
  const [levelIndex, setLevelIndex] = useState(0);
  const [shown, setShown] = useState(100);
  const [session, setSession] = useState<HalfMateSession | null>(null);

  useEffect(() => {
    if (lists) return;
    let cancelled = false;
    Promise.all(
      HALF_MATE_URLS.map((url) =>
        fetch(url).then((response) => {
          if (!response.ok) throw new Error(String(response.status));
          return response.text();
        }),
      ),
    )
      .then((texts) => {
        const parsed = texts.map(parseMateList);
        halfMateListsCache = parsed;
        if (!cancelled) setLists(parsed);
      })
      .catch(() => {
        if (!cancelled) setLoadFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [lists]);

  const persist = (value: HalfMateSession, solved: boolean, elapsedMs: number) => {
    const key = halfMateKey(value.entry, value.index);
    setProgress((current) =>
      recordHalfMateAttempt(current, key, solved, value.state.tries, elapsedMs),
    );
  };

  const start = (index: number, level = levelIndex) => {
    const entry = lists?.[level]?.[index];
    const state = entry ? createHalfMate(entry) : null;
    if (!entry || !state) return;
    if (session && session.state.status !== "solved" && session.state.tries > 0) {
      persist(session, false, 0);
    }
    setSession({ index, entry, state, startedAt: Date.now() });
  };

  const openPosition = (index: number) => {
    if (onStartMate) {
      onStartMate("mateHalf", { levelIndex, positionIndex: index });
    } else {
      start(index);
    }
  };

  // Start a position opened from a training tab exactly once, after its list loads.
  const autoStarted = useRef(false);
  useEffect(() => {
    if (!initial || autoStarted.current || !lists) return;
    const entries = lists[initial.levelIndex];
    if (!entries || entries.length === 0) return;
    const firstUnsolved = entries.findIndex(
      (entry, index) => !progress[halfMateKey(entry, index)]?.solved,
    );
    const index = initial.positionIndex ?? (firstUnsolved >= 0 ? firstUnsolved : 0);
    if (!entries[index]) return;
    autoStarted.current = true;
    setLevelIndex(initial.levelIndex);
    start(index, initial.levelIndex);
  }, [initial, lists, progress]);

  const handleMove = (orig: string, dest: string) => {
    if (!session) return;
    const next = playHalfMateMove(session.state, `${orig}${dest}`);
    const updated = { ...session, state: next };
    setSession(updated);
    if (next.status === "solved") persist(updated, true, Date.now() - session.startedAt);
  };

  const showHint = () => {
    if (!session) return;
    setSession({ ...session, state: halfMateHint(session.state) });
  };

  if (loadFailed) {
    return (
      <Text size="sm" c="red">
        {t("Training.MateCourseLoadFailed")}
      </Text>
    );
  }
  if (!lists) {
    return (
      <Group justify="center" py="xl">
        <Loader size="sm" />
      </Group>
    );
  }

  const entries = lists[levelIndex] ?? [];
  const boardPos = session ? positionFromFen(session.state.boardFen)[0] : null;
  const orientation = session ? (positionFromFen(session.entry.fen)[0]?.turn ?? "white") : "white";
  const expected = session ? expectedHalfMateMove(session.state) : null;
  const firstUnsolved = entries.findIndex(
    (entry, index) => !progress[halfMateKey(entry, index)]?.solved,
  );
  const startTarget = session?.index ?? (firstUnsolved >= 0 ? firstUnsolved : 0);

  const boardNode = (
    <TrainingBoard>
      {session ? (
        <Chessground
          key={`${session.index}-${session.state.ply}-${session.state.tries}`}
          fen={session.state.boardFen}
          orientation={orientation}
          coordinates={tabbed}
          animation={{ enabled: false }}
          turnColor={boardPos?.turn ?? "white"}
          check={boardPos?.isCheck() ?? false}
          movable={{
            free: false,
            color: isHalfMateUserTurn(session.state) ? (boardPos?.turn ?? "white") : undefined,
            dests:
              isHalfMateUserTurn(session.state) && boardPos
                ? chessgroundDests(boardPos)
                : undefined,
            events: { after: handleMove },
          }}
        />
      ) : (
        <Stack align="center" justify="center" w="100%" h="100%" gap={4}>
          <Text size="xs" c="dimmed">
            {t("Training.SelectBlock")}
          </Text>
        </Stack>
      )}
    </TrainingBoard>
  );

  const levelButtons = (
    <Group gap={4}>
      {HALF_MATE_URLS.map((url, index) => (
        <Button
          key={url}
          size="compact-xs"
          radius="xs"
          variant={index === levelIndex ? "filled" : "default"}
          onClick={() => {
            setLevelIndex(index);
            setShown(100);
            setSession(null);
          }}
        >
          {index + 1}
        </Button>
      ))}
    </Group>
  );

  const entryRows = entries.slice(0, shown).map((entry, index) => {
    const record = progress[halfMateKey(entry, index)];
    const active = session?.index === index;
    return (
      <UnstyledButton
        key={halfMateKey(entry, index)}
        onClick={() => openPosition(index)}
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
          width: "100%",
          padding: "7px 10px",
          borderBottom: "1px solid var(--ui-border-subtle)",
          fontSize: 12.5,
          background: active ? "var(--ui-accent-soft)" : "transparent",
          color: active ? "var(--ui-accent-ink)" : "var(--ui-ink)",
        }}
      >
        <span>
          {t("Training.Position")} {index + 1}
        </span>
        <span
          style={{
            fontSize: 10.5,
            fontFamily: "var(--ui-mono)",
            color: active ? "var(--ui-accent-ink)" : "var(--ui-ink-muted)",
            flex: "none",
          }}
        >
          {record?.solved ? "✓ " : ""}
          {record?.tries ? `${record.tries}✗ ` : ""}
          {record?.bestTimeMs ? formatDuration(record.bestTimeMs) : ""}
        </span>
      </UnstyledButton>
    );
  });

  const loadMore = entries.length > shown && (
    <Button
      size="compact-xs"
      radius="xs"
      variant="subtle"
      onClick={() => setShown((value) => value + 100)}
    >
      {t("Training.Next")}
    </Button>
  );

  const statusBody = session ? (
    <Stack gap={4}>
      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" fw={600} truncate>
          {t("Training.Position")} {session.index + 1}
        </Text>
        <Text size="10.5px" c="dimmed" ff="monospace" style={{ flex: "none" }}>
          {session.state.tries}✗
        </Text>
      </Group>
      {session.state.status === "solved" ? (
        <Text size="11px" fw={600} c="teal">
          {t("Training.PositionSolved")}
        </Text>
      ) : session.state.status === "wrong" ? (
        <Text size="11px" fw={600} c="red">
          {t("Training.WrongMoveRepeat")}
        </Text>
      ) : (
        <Text size="11px" c="dimmed">
          {isHalfMateUserTurn(session.state) ? t("Training.YourMove") : t("Training.OpponentMove")}
          {expected ? ` · ${expected.san}` : ""}
        </Text>
      )}
      {session.state.hint && (
        <Text size="10.5px" c="dimmed" ff="monospace">
          {t("Training.Hint")}: {session.state.hint}
        </Text>
      )}
      <Group gap={4} mt={2}>
        {session.state.status !== "solved" && (
          <Button size="compact-xs" radius="xs" variant="default" onClick={showHint}>
            {t("Training.Hint")}
          </Button>
        )}
        <Button
          size="compact-xs"
          radius="xs"
          variant="default"
          onClick={() => start(session.index)}
        >
          {t("Training.Restart")}
        </Button>
        <Button size="compact-xs" radius="xs" variant="subtle" onClick={() => setSession(null)}>
          {t("Training.Close")}
        </Button>
      </Group>
    </Stack>
  ) : (
    <Text size="11px" c="dimmed" lh={1.4}>
      {t("Training.MateIn1HalfHint")}
    </Text>
  );

  const footer = (
    <Group justify="space-between" align="center" pt={2}>
      <Text size="xs" c="dimmed">
        {t("Training.MateIn1Half")} · {levelIndex + 1}
      </Text>
      <Group gap="xs">
        {onClose && (
          <Button variant="default" size="xs" radius="xs" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
        )}
        <Button
          size="xs"
          radius="xs"
          disabled={entries.length === 0}
          onClick={() => {
            if (onStartMate) {
              onStartMate("mateHalf", { levelIndex, positionIndex: startTarget });
            } else {
              start(startTarget);
            }
          }}
        >
          {t("Training.StartDrill")}
        </Button>
      </Group>
    </Group>
  );

  if (tabbed) {
    return (
      <TrainingTabLayout board={boardNode}>
        <div style={{ flex: "none" }}>
          <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
            {statusBody}
          </TrainingSection>
          {footer}
        </div>
        <TrainingListSection
          title={t("Training.MateIn1Half")}
          action={<TrainingTag>{levelIndex + 1}</TrainingTag>}
          toolbar={levelButtons}
        >
          {entryRows}
          {loadMore}
        </TrainingListSection>
      </TrainingTabLayout>
    );
  }

  return (
    <>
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
            }}
          >
            <Text size="xs" fw={600}>
              {t("Training.MateIn1Half")}
            </Text>
          </div>
          <Stack gap="xs" p="xs">
            {levelButtons}
            <ScrollArea h={296} offsetScrollbars scrollbarSize={6}>
              <Stack gap={0}>
                {entryRows}
                {loadMore}
              </Stack>
            </ScrollArea>
          </Stack>
        </Paper>

        <Stack gap="xs" w={268} style={{ flex: "none" }}>
          <div
            style={{
              width: 268,
              height: 268,
              overflow: "hidden",
              border: "1px solid var(--ui-border)",
              display: "flex",
              alignItems: "flex-end",
            }}
          >
            {boardNode}
          </div>

          <Paper withBorder radius="xs" p="xs" style={{ background: "var(--ui-surface-subtle)" }}>
            {statusBody}
          </Paper>
        </Stack>
      </Group>
      {footer}
    </>
  );
}
