import {
  Alert,
  Badge,
  Button,
  Checkbox,
  Group,
  Modal,
  MultiSelect,
  NumberInput,
  Paper,
  ScrollArea,
  SegmentedControl,
  Select,
  Stack,
  Table,
  Text,
  TextInput,
} from "@mantine/core";
import { IconAlertCircle } from "@tabler/icons-react";
import { isAbsolute, resolve } from "@tauri-apps/api/path";
import { open } from "@tauri-apps/plugin-dialog";
import { mkdir } from "@tauri-apps/plugin-fs";
import { useAtomValue } from "jotai";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { enginesAtom } from "@/state/atoms";
import type { OpponentSettings } from "@/components/boards/OpponentForm";
import { useDocumentDir } from "@/utils/directories";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import type { LocalEngine } from "@/utils/engines";
import { type VariantKey, VARIANTS, variantInfo } from "@/utils/variants";
import {
  computeStandings,
  defaultSwissRounds,
  generateKnockoutRound,
  generateRoundRobinSchedule,
  generateSwissRound,
  type TournamentPairing,
  type TournamentPlan,
  type TournamentGameRule,
} from "@/utils/tournament";

export type EngineEventMode = "match" | "tournament";
const defaultGameRule = (): TournamentGameRule => ({
  variant: "standard",
  remove: "none",
  whiteMinutes: 3,
  blackMinutes: 3,
  increment: 2,
});

const OPENING_POOL_URL = "/training/library/IntFiles/40H-Openings.epd";
let openingPoolPromise: Promise<string[]> | null = null;

/** Loads the bundled 40-move opening positions once per session. */
function loadOpeningPool(): Promise<string[]> {
  openingPoolPromise ??= fetch(OPENING_POOL_URL)
    .then((response) => {
      if (!response.ok) throw new Error(`${response.status} ${OPENING_POOL_URL}`);
      return response.text();
    })
    .then((text) =>
      text
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean),
    )
    .catch((error) => {
      openingPoolPromise = null;
      throw error;
    });
  return openingPoolPromise;
}

export function EngineEventModal({
  opened,
  initialMode = "match",
  onClose,
  onStartMatch,
  onStartTournament,
}: {
  opened: boolean;
  initialMode?: EngineEventMode;
  onClose: () => void;
  onStartMatch: (opts: {
    white: OpponentSettings;
    black: OpponentSettings;
    label: string;
    gameRule?: TournamentGameRule;
  }) => void;
  onStartTournament: (plan: TournamentPlan, dirPath?: string | null) => void;
}) {
  const { t } = useTranslation();
  const engines = useAtomValue(enginesAtom);
  const localEngines = useMemo(
    () => (engines ?? []).filter((e): e is LocalEngine => e.type === "local"),
    [engines],
  );

  const [mode, setMode] = useState<EngineEventMode>(initialMode);
  const [whiteName, setWhiteName] = useState<string | null>(null);
  const [blackName, setBlackName] = useState<string | null>(null);
  const [selectedNames, setSelectedNames] = useState<string[]>([]);
  const [humanSlots, setHumanSlots] = useState<string[]>(["Player 1", "Player 2"]);
  const participantData = useMemo(
    () => [
      {
        group: t("EngineEvent.EnginesGroup"),
        items: localEngines.map((engine) => ({ value: engine.name, label: engine.name })),
      },
      {
        group: t("EngineEvent.HumansGroup"),
        items: humanSlots.map((name) => ({ value: name, label: name })),
      },
    ],
    [localEngines, humanSlots, t],
  );
  const addHuman = () => {
    const name = `Player ${humanSlots.length + 1}`;
    setHumanSlots((old) => [...old, name]);
    if (mode === "tournament") setSelectedNames((old) => [...old, name]);
  };
  const [doubleRound, setDoubleRound] = useState(true);
  const [minutes, setMinutes] = useState(3);
  const [increment, setIncrement] = useState(2);
  const [customPairings, setCustomPairings] = useState<TournamentPairing[]>([]);
  const [format, setFormat] = useState<TournamentPlan["format"]>("roundRobin");
  const [swissRounds, setSwissRounds] = useState(3);
  const [winPoints, setWinPoints] = useState(1);
  const [drawPoints, setDrawPoints] = useState(0.5);
  const [gameRules, setGameRules] = useState<TournamentGameRule[]>([defaultGameRule()]);
  const [openingPoolError, setOpeningPoolError] = useState(false);
  const [drawPath, setDrawPath] = useState<"nextGame" | "armageddon" | "draw">("armageddon");
  const [pendingPlan, setPendingPlan] = useState<TournamentPlan | null>(null);
  const [saveStep, setSaveStep] = useState<"ask" | "path">("ask");
  const [savePath, setSavePath] = useState("");
  const [saveError, setSaveError] = useState("");
  const [saving, setSaving] = useState(false);
  const [validating, setValidating] = useState(false);
  const [startError, setStartError] = useState("");
  const documentDir = useDocumentDir();

  useEffect(() => {
    if (opened) {
      setPendingPlan(null);
      setSaveStep("ask");
      setSaveError("");
    }
  }, [opened]);

  useEffect(() => {
    setMode(initialMode);
    if (!whiteName) {
      if (localEngines.length > 0) {
        setWhiteName(localEngines[0].name);
        setBlackName((localEngines[1] ?? localEngines[0]).name);
        setSelectedNames(localEngines.map((e) => e.name));
      } else {
        setWhiteName("Player 1");
        setBlackName("Player 2");
      }
    }
  }, [initialMode, opened, localEngines, whiteName]);

  const baseSchedule = useMemo(() => {
    if (format === "custom") {
      return customPairings
        .map((pairing, index) => ({ pairing, index }))
        .sort((a, b) => a.pairing.round - b.pairing.round || a.index - b.index)
        .map(({ pairing }, board) => ({ ...pairing, board: board + 1 }));
    }
    if (format === "knockout") return generateKnockoutRound(selectedNames, 1);
    if (format === "swiss")
      return generateSwissRound(selectedNames, [], 1, {
        win: winPoints,
        draw: drawPoints,
        loss: 0,
      }).pairings;
    return generateRoundRobinSchedule(selectedNames, doubleRound);
  }, [customPairings, selectedNames, doubleRound, format, winPoints, drawPoints]);
  const schedule = useMemo(
    () =>
      baseSchedule.flatMap((pairing) =>
        gameRules.map((rule, index) => ({ ...pairing, gameNumber: index + 1, rule })),
      ),
    [baseSchedule, gameRules],
  );
  const invalidCustomPairings =
    format === "custom" &&
    customPairings.some(
      (pairing) =>
        !selectedNames.includes(pairing.white) ||
        !selectedNames.includes(pairing.black) ||
        pairing.white === pairing.black,
    );
  const canStartTournament =
    selectedNames.length >= 2 &&
    gameRules.length > 0 &&
    baseSchedule.length > 0 &&
    !invalidCustomPairings;
  const isEngineName = (name: string | null) =>
    Boolean(name) && localEngines.some((engine) => engine.name === name);
  const matchHasEngine = isEngineName(whiteName) || isEngineName(blackName);

  const startPendingPlan = async (plan: TournamentPlan, dirPath: string | null = null) => {
    if (validating) return;
    setValidating(true);
    setStartError("");
    try {
      const variants = [...new Set(plan.gameRules.map((rule) => rule.variant))];
      const humans = new Set(plan.humanPlayers ?? []);
      for (const variant of variants) {
        for (const name of plan.engines) {
          if (humans.has(name)) continue;
          const engine = localEngines.find((item) => item.name === name);
          if (!engine) throw new Error(t("EngineEvent.EngineUnavailable", { engine: name }));
          if (!(await engineCanPlayVariant(engine, variant, variantInfo(variant).startFen()))) {
            throw new Error(
              t("EngineEvent.EngineCannotPlayVariant", {
                engine: engine.name,
                variant: variantInfo(variant).label,
              }),
            );
          }
        }
      }
      onStartTournament(plan, dirPath);
      setPendingPlan(null);
    } catch (err) {
      setStartError(err instanceof Error ? err.message : String(err));
    } finally {
      setValidating(false);
    }
  };

  const resolveSaveTarget = async (path: string) => {
    if (await isAbsolute(path)) return path;
    if (!documentDir) throw new Error(t("EngineEvent.AbsolutePath"));
    return resolve(documentDir, path);
  };

  const saveAndStart = async () => {
    if (!pendingPlan) return;
    const path = savePath.trim();
    if (!path) {
      setSaveError(t("EngineEvent.ChooseFolderFirst"));
      return;
    }
    setSaving(true);
    setSaveError("");
    try {
      const target = await resolveSaveTarget(path);
      await mkdir(target, { recursive: true });
      await startPendingPlan(pendingPlan, target);
    } catch (err) {
      setSaveError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const browseSavePath = async () => {
    try {
      const selected = await open({ directory: true, defaultPath: savePath || documentDir });
      if (selected) setSavePath(selected);
    } catch (err) {
      setSaveError(err instanceof Error ? err.message : String(err));
    }
  };

  const standings = useMemo(
    () => computeStandings(selectedNames, schedule),
    [selectedNames, schedule],
  );

  const resolveOpponent = (name: string): OpponentSettings | null => {
    const timeControl = { seconds: minutes * 60_000, increment: increment * 1_000 };
    if (humanSlots.includes(name)) {
      return { type: "human", name, timeControl, timeUnit: "m", incrementUnit: "s" };
    }
    const engine = localEngines.find((e) => e.name === name);
    if (!engine) return null;
    return {
      type: "engine",
      engine,
      go: { t: "Time", c: minutes * 60_000 },
      timeControl,
      timeUnit: "m",
      incrementUnit: "s",
    };
  };

  const launchPairing = (
    wName: string,
    bName: string,
    label: string,
    gameRule?: TournamentGameRule,
  ) => {
    const white = resolveOpponent(wName);
    const black = resolveOpponent(bName);
    if (!white || !black) return;
    onStartMatch({ white, black, label, gameRule });
    onClose();
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={700} size="md">
          {mode === "match" ? t("EngineEvent.MatchTitle") : t("EngineEvent.TournamentTitle")}
        </Text>
      }
      size={660}
      centered
      padding="lg"
      styles={{
        content: {
          maxHeight: "calc(100dvh - 2rem)",
          display: "flex",
          flexDirection: "column",
        },
        body: {
          flex: "1 1 auto",
          minHeight: 0,
          overflowY: "auto",
        },
      }}
    >
      <Stack gap="md">
        <SegmentedControl
          fullWidth
          size="xs"
          value={mode}
          onChange={(v) => setMode(v as EngineEventMode)}
          data={[
            { label: t("EngineEvent.MatchTitle"), value: "match" },
            { label: t("EngineEvent.TournamentTitle"), value: "tournament" },
          ]}
        />

        {mode === "tournament" && (
          <Group justify="flex-end">
            <Button size="compact-xs" variant="light" onClick={addHuman}>
              {t("EngineEvent.AddHuman")}
            </Button>
            <Text size="xs" c="dimmed">
              {t("EngineEvent.HumanSlots", { count: humanSlots.length })}
            </Text>
          </Group>
        )}

        {localEngines.length === 0 && (
          <Alert
            icon={<IconAlertCircle size={16} />}
            color="blue"
            title={t("EngineEvent.NoEngines")}
          >
            {t("EngineEvent.NoEnginesDesc")}
          </Alert>
        )}

        {mode === "match" && (
          <Group grow>
            <NumberInput
              size="sm"
              label={t("EngineEvent.Minutes")}
              min={1}
              max={120}
              value={minutes}
              onChange={(v) => setMinutes(typeof v === "number" ? v : 3)}
            />
            <NumberInput
              size="sm"
              label={t("EngineEvent.IncrementSecondsShort")}
              min={0}
              max={60}
              value={increment}
              onChange={(v) => setIncrement(typeof v === "number" ? v : 2)}
            />
          </Group>
        )}

        {mode === "match" ? (
          <>
            <Group grow>
              <Select
                size="sm"
                label={t("Fen.White")}
                value={whiteName}
                onChange={setWhiteName}
                data={participantData}
              />
              <Select
                size="sm"
                label={t("Fen.Black")}
                value={blackName}
                onChange={setBlackName}
                data={participantData}
              />
            </Group>
            {whiteName && blackName && !matchHasEngine && (
              <Text size="xs" c="red">
                {t("EngineEvent.NeedEngine")}
              </Text>
            )}
          </>
        ) : (
          <Stack gap="sm">
            <Group align="flex-end" gap="xs" wrap="nowrap">
              <MultiSelect
                size="sm"
                style={{ flex: 1 }}
                label={t("EngineEvent.Participants")}
                value={selectedNames}
                onChange={(vals) => {
                  setSelectedNames(vals);
                  setCustomPairings((old) =>
                    old.filter(
                      (pairing) => vals.includes(pairing.white) && vals.includes(pairing.black),
                    ),
                  );
                }}
                data={participantData}
                placeholder={t("EngineEvent.SelectParticipants")}
              />
            </Group>
            <Select
              size="sm"
              label={t("EngineEvent.TournamentFormat")}
              value={format}
              onChange={(v) => {
                const nextFormat = (v as TournamentPlan["format"]) ?? "roundRobin";
                setFormat(nextFormat);
                if (nextFormat === "custom" && customPairings.length === 0) {
                  setCustomPairings(generateRoundRobinSchedule(selectedNames, false));
                }
                if (nextFormat === "swiss") {
                  setSwissRounds(defaultSwissRounds(selectedNames.length));
                }
              }}
              data={[
                { value: "roundRobin", label: t("EngineEvent.RoundRobin") },
                { value: "knockout", label: t("EngineEvent.Knockout") },
                { value: "swiss", label: t("EngineEvent.Swiss") },
                { value: "custom", label: t("EngineEvent.CustomPairings") },
              ]}
            />
            {format === "roundRobin" && (
              <Checkbox
                size="xs"
                label={t("EngineEvent.DoubleRoundRobin")}
                checked={doubleRound}
                onChange={(e) => setDoubleRound(e.currentTarget.checked)}
              />
            )}
            {format === "swiss" && (
              <Group grow align="flex-end">
                <NumberInput
                  size="sm"
                  label={t("EngineEvent.SwissRounds")}
                  min={1}
                  max={30}
                  value={swissRounds}
                  onChange={(v) => setSwissRounds(typeof v === "number" ? v : 1)}
                />
                <NumberInput
                  size="sm"
                  label={t("EngineEvent.WinPoints")}
                  min={0}
                  max={3}
                  step={0.5}
                  value={winPoints}
                  onChange={(v) => setWinPoints(typeof v === "number" ? v : 1)}
                />
                <NumberInput
                  size="sm"
                  label={t("EngineEvent.DrawPoints")}
                  min={0}
                  max={3}
                  step={0.5}
                  value={drawPoints}
                  onChange={(v) => setDrawPoints(typeof v === "number" ? v : 0.5)}
                />
              </Group>
            )}

            {format === "custom" && (
              <Paper withBorder p="sm" radius="sm">
                <Stack gap="xs">
                  <Group justify="space-between">
                    <Text size="sm" fw={600}>
                      {t("EngineEvent.PairingsAndRounds")}
                    </Text>
                    <Button
                      size="xs"
                      variant="light"
                      disabled={selectedNames.length < 2}
                      onClick={() =>
                        setCustomPairings((old) => [
                          ...old,
                          {
                            round: Math.max(1, ...old.map((pairing) => pairing.round)),
                            board: old.length + 1,
                            white: selectedNames[0],
                            black: selectedNames[1],
                            result: "*",
                          },
                        ])
                      }
                    >
                      {t("EngineEvent.AddPairing")}
                    </Button>
                  </Group>
                  {customPairings.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      {t("EngineEvent.AddFixture")}
                    </Text>
                  ) : (
                    customPairings.map((pairing, index) => (
                      <Group key={index} align="flex-end">
                        <NumberInput
                          size="xs"
                          label={t("EngineEvent.Round")}
                          min={1}
                          max={999}
                          value={pairing.round}
                          w={88}
                          onChange={(value) =>
                            setCustomPairings((old) =>
                              old.map((item, itemIndex) =>
                                itemIndex === index
                                  ? { ...item, round: typeof value === "number" ? value : 1 }
                                  : item,
                              ),
                            )
                          }
                        />
                        <Select
                          size="xs"
                          label={t("Fen.White")}
                          value={pairing.white}
                          data={selectedNames
                            .filter((name) => name !== pairing.black)
                            .map((name) => ({ value: name, label: name }))}
                          style={{ flex: "1 1 130px" }}
                          onChange={(value) =>
                            setCustomPairings((old) =>
                              old.map((item, itemIndex) =>
                                itemIndex === index && value ? { ...item, white: value } : item,
                              ),
                            )
                          }
                        />
                        <Select
                          size="xs"
                          label={t("Fen.Black")}
                          value={pairing.black}
                          data={selectedNames
                            .filter((name) => name !== pairing.white)
                            .map((name) => ({ value: name, label: name }))}
                          style={{ flex: "1 1 130px" }}
                          onChange={(value) =>
                            setCustomPairings((old) =>
                              old.map((item, itemIndex) =>
                                itemIndex === index && value ? { ...item, black: value } : item,
                              ),
                            )
                          }
                        />
                        <Button
                          size="compact-xs"
                          variant="subtle"
                          color="red"
                          onClick={() =>
                            setCustomPairings((old) =>
                              old.filter((_, itemIndex) => itemIndex !== index),
                            )
                          }
                        >
                          {t("Common.Remove")}
                        </Button>
                      </Group>
                    ))
                  )}
                  {invalidCustomPairings && (
                    <Text size="xs" c="red">
                      {t("EngineEvent.FixtureNeedsTwo")}
                    </Text>
                  )}
                </Stack>
              </Paper>
            )}

            <Paper withBorder p="sm" radius="sm">
              <Stack gap="xs">
                <Group justify="space-between">
                  <Text size="sm" fw={600}>
                    {t("EngineEvent.GameRules")}
                  </Text>
                  <Badge size="xs" variant="light">
                    {drawPath === "armageddon"
                      ? t("EngineEvent.ArmageddonTied")
                      : drawPath === "nextGame"
                        ? t("EngineEvent.ExtraGameOnTie")
                        : t("EngineEvent.TiesStand")}
                  </Badge>
                </Group>
                {drawPath === "armageddon" && (
                  <Text size="xs" c="dimmed">
                    {t("EngineEvent.ArmageddonDesc")}
                  </Text>
                )}
                {format === "knockout" && (
                  <Text size="xs" c="dimmed">
                    {t("EngineEvent.KnockoutDesc")}
                  </Text>
                )}
                {format === "custom" && (
                  <Text size="xs" c="dimmed">
                    {t("EngineEvent.CustomDesc")}
                  </Text>
                )}
                {format === "swiss" && (
                  <Text size="xs" c="dimmed">
                    {t("EngineEvent.SwissDesc")}
                  </Text>
                )}
                {gameRules.map((rule, index) => (
                  <Paper key={index} p="xs" radius="xs" bg="var(--mantine-color-default-hover)">
                    <Stack gap="xs">
                      <Group justify="space-between">
                        <Text size="xs" fw={600}>
                          {index === gameRules.length - 1 && drawPath === "armageddon"
                            ? t("EngineEvent.GameArmageddon", { number: index + 1 })
                            : t("EngineEvent.GameNumber", { number: index + 1 })}
                        </Text>
                        {gameRules.length > 1 && (
                          <Button
                            size="compact-xs"
                            variant="subtle"
                            color="red"
                            onClick={() => setGameRules((old) => old.filter((_, i) => i !== index))}
                          >
                            {t("Common.Remove")}
                          </Button>
                        )}
                      </Group>
                      <Group grow align="flex-end">
                        <Select
                          size="xs"
                          label={t("EngineEvent.Variant")}
                          value={rule.variant}
                          data={VARIANTS.map((item) => ({
                            value: item.key,
                            label: item.label,
                          }))}
                          onChange={(v) =>
                            setGameRules((old) =>
                              old.map((x, i) => {
                                if (i !== index) return x;
                                const next = (v as VariantKey | null) ?? "standard";
                                return {
                                  ...x,
                                  variant: next,
                                  openingFen: next === "standard" ? x.openingFen : undefined,
                                  ...(next === "standard" || next === "chess960"
                                    ? {}
                                    : { remove: "none" as const }),
                                };
                              }),
                            )
                          }
                        />
                        <Select
                          size="xs"
                          label={t("EngineEvent.RemovePieceFrom")}
                          disabled={rule.variant !== "standard" && rule.variant !== "chess960"}
                          value={rule.remove}
                          data={[
                            { value: "none", label: t("EngineEvent.NoHandicap") },
                            { value: "whitePawn", label: t("EngineEvent.WhitePawn") },
                            { value: "whiteKnight", label: t("EngineEvent.WhiteKnight") },
                            { value: "blackPawn", label: t("EngineEvent.BlackPawn") },
                            { value: "blackKnight", label: t("EngineEvent.BlackKnight") },
                          ]}
                          onChange={(v) =>
                            setGameRules((old) =>
                              old.map((x, i) =>
                                i === index
                                  ? { ...x, remove: (v as TournamentGameRule["remove"]) ?? "none" }
                                  : x,
                              ),
                            )
                          }
                        />
                      </Group>
                      <Group grow>
                        <NumberInput
                          size="xs"
                          label={t("EngineEvent.WhiteMinutes")}
                          min={1}
                          max={180}
                          value={rule.whiteMinutes}
                          onChange={(v) =>
                            setGameRules((old) =>
                              old.map((x, i) =>
                                i === index
                                  ? { ...x, whiteMinutes: typeof v === "number" ? v : 3 }
                                  : x,
                              ),
                            )
                          }
                        />
                        <NumberInput
                          size="xs"
                          label={t("EngineEvent.BlackMinutes")}
                          min={1}
                          max={180}
                          value={rule.blackMinutes}
                          onChange={(v) =>
                            setGameRules((old) =>
                              old.map((x, i) =>
                                i === index
                                  ? { ...x, blackMinutes: typeof v === "number" ? v : 3 }
                                  : x,
                              ),
                            )
                          }
                        />
                      </Group>
                      <NumberInput
                        size="xs"
                        label={t("EngineEvent.IncrementSeconds")}
                        min={0}
                        max={60}
                        value={rule.increment}
                        onChange={(v) =>
                          setGameRules((old) =>
                            old.map((x, i) =>
                              i === index ? { ...x, increment: typeof v === "number" ? v : 0 } : x,
                            ),
                          )
                        }
                      />
                      <Checkbox
                        size="xs"
                        label={t("EngineEvent.RandomOpening", "Random opening")}
                        checked={Boolean(rule.openingFen)}
                        disabled={rule.variant !== "standard"}
                        onChange={(event) => {
                          if (!event.currentTarget.checked) {
                            setGameRules((old) =>
                              old.map((x, i) =>
                                i === index ? { ...x, openingFen: undefined } : x,
                              ),
                            );
                            return;
                          }
                          setOpeningPoolError(false);
                          void loadOpeningPool()
                            .then((fens) =>
                              setGameRules((old) =>
                                old.map((x, i) =>
                                  i === index
                                    ? {
                                        ...x,
                                        openingFen: fens[Math.floor(Math.random() * fens.length)],
                                      }
                                    : x,
                                ),
                              ),
                            )
                            .catch(() => setOpeningPoolError(true));
                        }}
                      />
                      {rule.openingFen && (
                        <Text size="xs" c="dimmed" lineClamp={1}>
                          {rule.openingFen}
                        </Text>
                      )}
                      {openingPoolError && (
                        <Text size="xs" c="red">
                          {t(
                            "EngineEvent.RandomOpeningUnavailable",
                            "The opening pool is not available in this build.",
                          )}
                        </Text>
                      )}
                    </Stack>
                  </Paper>
                ))}
                <Group justify="space-between" align="flex-end">
                  <Select
                    size="xs"
                    label={t("EngineEvent.IfStillTied")}
                    value={drawPath}
                    onChange={(v) => setDrawPath((v as typeof drawPath) ?? "armageddon")}
                    data={[
                      { value: "armageddon", label: t("EngineEvent.PlayArmageddon") },
                      { value: "nextGame", label: t("EngineEvent.PlayNextGame") },
                      { value: "draw", label: t("EngineEvent.KeepDraw") },
                    ]}
                  />
                  <Button
                    size="xs"
                    variant="light"
                    onClick={() => setGameRules((old) => [...old, defaultGameRule()])}
                  >
                    {t("EngineEvent.AddGameRule")}
                  </Button>
                </Group>
              </Stack>
            </Paper>
            {schedule.length > 0 && (
              <>
                <ScrollArea h={180} offsetScrollbars scrollbarSize={6}>
                  <Table striped highlightOnHover fz="xs">
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>{t("EngineEvent.Rd")}</Table.Th>
                        <Table.Th>{t("EngineEvent.Game")}</Table.Th>
                        <Table.Th>{t("Fen.White")}</Table.Th>
                        <Table.Th>{t("Fen.Black")}</Table.Th>
                        <Table.Th>{t("EngineEvent.Rules")}</Table.Th>
                      </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                      {schedule.map((p, idx) => (
                        <Table.Tr key={`${p.round}-${p.board}-${idx}`}>
                          <Table.Td>{p.round}</Table.Td>
                          <Table.Td>{p.gameNumber}</Table.Td>
                          <Table.Td>{p.white}</Table.Td>
                          <Table.Td>{p.black}</Table.Td>
                          <Table.Td>
                            {variantInfo(p.rule.variant).shortLabel}
                            {p.rule.remove !== "none" ? ` · ${p.rule.remove}` : ""} ·{" "}
                            {p.rule.whiteMinutes}+{p.rule.blackMinutes}m
                          </Table.Td>
                        </Table.Tr>
                      ))}
                    </Table.Tbody>
                  </Table>
                </ScrollArea>

                <Group gap="xs">
                  <Badge size="xs" variant="light">
                    {t("EngineEvent.ScheduledGames", { count: schedule.length })}
                  </Badge>
                  <Badge size="xs" color="teal" variant="light">
                    {t("EngineEvent.ParticipantsCount", { count: standings.length })}
                  </Badge>
                </Group>
              </>
            )}
          </Stack>
        )}

        {pendingPlan && (
          <Paper withBorder p="sm" radius="sm">
            <Stack gap="xs">
              {startError && (
                <Alert
                  color="red"
                  icon={<IconAlertCircle size={16} />}
                  title={t("EngineEvent.CannotStart")}
                >
                  {startError}
                </Alert>
              )}
              {saveStep === "ask" ? (
                <>
                  <Text size="sm" fw={600}>
                    {t("EngineEvent.SaveGames")}
                  </Text>
                  <Text size="xs" c="dimmed">
                    {t("EngineEvent.SaveGamesDesc")}
                  </Text>
                  <Group justify="flex-end">
                    <Button
                      size="xs"
                      variant="default"
                      loading={validating}
                      onClick={() => void startPendingPlan(pendingPlan)}
                    >
                      {t("EngineEvent.NoStartNow")}
                    </Button>
                    <Button size="xs" onClick={() => setSaveStep("path")}>
                      {t("EngineEvent.YesChooseFolder")}
                    </Button>
                  </Group>
                </>
              ) : (
                <>
                  <Text size="sm" fw={600}>
                    {t("EngineEvent.TournamentFolder")}
                  </Text>
                  <Group align="flex-end" wrap="nowrap">
                    <TextInput
                      size="xs"
                      style={{ flex: 1 }}
                      label={t("EngineEvent.Folder")}
                      placeholder={
                        documentDir
                          ? `${documentDir}/engine-tournament`
                          : "/path/to/engine-tournament"
                      }
                      value={savePath}
                      error={saveError || undefined}
                      onChange={(event) => {
                        setSavePath(event.currentTarget.value);
                        setSaveError("");
                      }}
                    />
                    <Button size="xs" variant="light" onClick={() => void browseSavePath()}>
                      {t("EngineEvent.Browse")}
                    </Button>
                  </Group>
                  <Group justify="space-between">
                    <Button
                      size="xs"
                      variant="default"
                      onClick={() => {
                        setSaveStep("ask");
                        setSaveError("");
                      }}
                    >
                      {t("EngineEvent.Back")}
                    </Button>
                    <Group gap="xs">
                      <Button size="xs" variant="subtle" onClick={() => setPendingPlan(null)}>
                        {t("Common.Cancel")}
                      </Button>
                      <Button size="xs" loading={saving} onClick={() => void saveAndStart()}>
                        {t("EngineEvent.SaveStart")}
                      </Button>
                    </Group>
                  </Group>
                </>
              )}
            </Stack>
          </Paper>
        )}

        <Group justify="flex-end">
          <Button variant="default" size="sm" onClick={onClose}>
            {t("EngineEvent.Close")}
          </Button>
          {mode === "match" && (
            <Button
              size="sm"
              disabled={!whiteName || !blackName || !matchHasEngine}
              onClick={() =>
                whiteName &&
                blackName &&
                launchPairing(whiteName, blackName, `${whiteName} vs ${blackName}`)
              }
            >
              {t("EngineEvent.StartMatch")}
            </Button>
          )}
          {mode === "tournament" && (
            <Button
              size="sm"
              disabled={!canStartTournament || pendingPlan !== null}
              onClick={() => {
                setPendingPlan({
                  format,
                  engines: selectedNames,
                  humanPlayers: selectedNames.filter((name) => humanSlots.includes(name)),
                  doubleRound,
                  pairings: baseSchedule,
                  gameRules,
                  drawPath,
                  ...(format === "swiss"
                    ? {
                        rounds: swissRounds,
                        points: { win: winPoints, draw: drawPoints, loss: 0 },
                      }
                    : {}),
                });
                setSaveStep("ask");
                setSaveError("");
              }}
            >
              {t("EngineEvent.StartTournament")}
            </Button>
          )}
        </Group>
      </Stack>
    </Modal>
  );
}
