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
import { enginesAtom } from "@/state/atoms";
import type { OpponentSettings } from "@/components/boards/OpponentForm";
import { useDocumentDir } from "@/utils/directories";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import type { LocalEngine } from "@/utils/engines";
import { type VariantKey, VARIANTS, variantInfo } from "@/utils/variants";
import {
  computeStandings,
  generateKnockoutRound,
  generateRoundRobinSchedule,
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
        group: "Engines",
        items: localEngines.map((engine) => ({ value: engine.name, label: engine.name })),
      },
      {
        group: "Humans",
        items: humanSlots.map((name) => ({ value: name, label: name })),
      },
    ],
    [localEngines, humanSlots],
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
  const [gameRules, setGameRules] = useState<TournamentGameRule[]>([defaultGameRule()]);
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
    return generateRoundRobinSchedule(selectedNames, doubleRound);
  }, [customPairings, selectedNames, doubleRound, format]);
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
          if (!engine) throw new Error(`Engine ${name} is no longer available.`);
          if (!(await engineCanPlayVariant(engine, variant, variantInfo(variant).startFen()))) {
            throw new Error(
              `${engine.name} cannot play ${variantInfo(variant).label}. Choose a compatible engine or change the tournament variant.`,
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
    if (!documentDir) throw new Error("Enter an absolute folder path.");
    return resolve(documentDir, path);
  };

  const saveAndStart = async () => {
    if (!pendingPlan) return;
    const path = savePath.trim();
    if (!path) {
      setSaveError("Choose a folder first.");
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
          {mode === "match" ? "Engine Match" : "Engine Tournament"}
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
            { label: "Engine Match", value: "match" },
            { label: "Engine Tournament", value: "tournament" },
          ]}
        />

        {mode === "tournament" && (
          <Group justify="flex-end">
            <Button size="compact-xs" variant="light" onClick={addHuman}>
              Add human player
            </Button>
            <Text size="xs" c="dimmed">
              {humanSlots.length} human slot{humanSlots.length === 1 ? "" : "s"} available
            </Text>
          </Group>
        )}

        {localEngines.length === 0 && (
          <Alert icon={<IconAlertCircle size={16} />} color="blue" title="No local UCI engines">
            You can still play a human match or add human players to a tournament. Add a local UCI
            engine in the Engines manager to include engines.
          </Alert>
        )}

        {mode === "match" && (
          <Group grow>
            <NumberInput
              size="sm"
              label="Minutes"
              min={1}
              max={120}
              value={minutes}
              onChange={(v) => setMinutes(typeof v === "number" ? v : 3)}
            />
            <NumberInput
              size="sm"
              label="Increment (s)"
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
                label="White"
                value={whiteName}
                onChange={setWhiteName}
                data={participantData}
              />
              <Select
                size="sm"
                label="Black"
                value={blackName}
                onChange={setBlackName}
                data={participantData}
              />
            </Group>
            {whiteName && blackName && !matchHasEngine && (
              <Text size="xs" c="red">
                At least one side must be an engine.
              </Text>
            )}
          </>
        ) : (
          <Stack gap="sm">
            <Group align="flex-end" gap="xs" wrap="nowrap">
              <MultiSelect
                size="sm"
                style={{ flex: 1 }}
                label="Participants"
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
                placeholder="Select engines or players…"
              />
            </Group>
            <Select
              size="sm"
              label="Tournament format"
              value={format}
              onChange={(v) => {
                const nextFormat = (v as TournamentPlan["format"]) ?? "roundRobin";
                setFormat(nextFormat);
                if (nextFormat === "custom" && customPairings.length === 0) {
                  setCustomPairings(generateRoundRobinSchedule(selectedNames, false));
                }
              }}
              data={[
                { value: "roundRobin", label: "Round robin" },
                { value: "knockout", label: "Single elimination (knockout)" },
                { value: "custom", label: "Custom pairings" },
              ]}
            />
            {format === "roundRobin" && (
              <Checkbox
                size="xs"
                label="Double round-robin (swap colors)"
                checked={doubleRound}
                onChange={(e) => setDoubleRound(e.currentTarget.checked)}
              />
            )}

            {format === "custom" && (
              <Paper withBorder p="sm" radius="sm">
                <Stack gap="xs">
                  <Group justify="space-between">
                    <Text size="sm" fw={600}>
                      Pairings and rounds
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
                      Add pairing
                    </Button>
                  </Group>
                  {customPairings.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      Add at least one fixture to start this tournament.
                    </Text>
                  ) : (
                    customPairings.map((pairing, index) => (
                      <Group key={index} align="flex-end">
                        <NumberInput
                          size="xs"
                          label="Round"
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
                          label="White"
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
                          label="Black"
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
                          Remove
                        </Button>
                      </Group>
                    ))
                  )}
                  {invalidCustomPairings && (
                    <Text size="xs" c="red">
                      Each fixture needs two different engines that are selected above.
                    </Text>
                  )}
                </Stack>
              </Paper>
            )}

            <Paper withBorder p="sm" radius="sm">
              <Stack gap="xs">
                <Group justify="space-between">
                  <Text size="sm" fw={600}>
                    Game rules
                  </Text>
                  <Badge size="xs" variant="light">
                    {drawPath === "armageddon"
                      ? "Armageddon on tied match"
                      : drawPath === "nextGame"
                        ? "One extra game on tie"
                        : "Ties stand"}
                  </Badge>
                </Group>
                {drawPath === "armageddon" && (
                  <Text size="xs" c="dimmed">
                    If all scheduled games are tied, play one Armageddon game; Black wins a draw.
                    Set Black&apos;s clock lower in the final game rule to give Black draw odds.
                  </Text>
                )}
                {format === "knockout" && (
                  <Text size="xs" c="dimmed">
                    Seed order sets first-round pairings. Later rounds depend on completed results.
                  </Text>
                )}
                {format === "custom" && (
                  <Text size="xs" c="dimmed">
                    Set the round and colors for each fixture. The selected game rules run in order
                    for every pairing.
                  </Text>
                )}
                {gameRules.map((rule, index) => (
                  <Paper key={index} p="xs" radius="xs" bg="var(--mantine-color-default-hover)">
                    <Stack gap="xs">
                      <Group justify="space-between">
                        <Text size="xs" fw={600}>
                          Game {index + 1}
                          {index === gameRules.length - 1 && drawPath === "armageddon"
                            ? " · Armageddon if match still tied"
                            : ""}
                        </Text>
                        {gameRules.length > 1 && (
                          <Button
                            size="compact-xs"
                            variant="subtle"
                            color="red"
                            onClick={() => setGameRules((old) => old.filter((_, i) => i !== index))}
                          >
                            Remove
                          </Button>
                        )}
                      </Group>
                      <Group grow align="flex-end">
                        <Select
                          size="xs"
                          label="Variant"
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
                          label="Remove a piece from"
                          disabled={rule.variant !== "standard" && rule.variant !== "chess960"}
                          value={rule.remove}
                          data={[
                            { value: "none", label: "No handicap" },
                            { value: "whitePawn", label: "White: pawn" },
                            { value: "whiteKnight", label: "White: knight" },
                            { value: "blackPawn", label: "Black: pawn" },
                            { value: "blackKnight", label: "Black: knight" },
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
                          label="White minutes"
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
                          label="Black minutes"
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
                        label="Increment (seconds)"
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
                    </Stack>
                  </Paper>
                ))}
                <Group justify="space-between" align="flex-end">
                  <Select
                    size="xs"
                    label="If the match is still tied"
                    value={drawPath}
                    onChange={(v) => setDrawPath((v as typeof drawPath) ?? "armageddon")}
                    data={[
                      { value: "armageddon", label: "Play Armageddon" },
                      { value: "nextGame", label: "Play the next game" },
                      { value: "draw", label: "Keep the draw" },
                    ]}
                  />
                  <Button
                    size="xs"
                    variant="light"
                    onClick={() => setGameRules((old) => [...old, defaultGameRule()])}
                  >
                    Add game rule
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
                        <Table.Th>Rd</Table.Th>
                        <Table.Th>Game</Table.Th>
                        <Table.Th>White</Table.Th>
                        <Table.Th>Black</Table.Th>
                        <Table.Th>Rules</Table.Th>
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
                    {schedule.length} scheduled games
                  </Badge>
                  <Badge size="xs" color="teal" variant="light">
                    {standings.length} participants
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
                <Alert color="red" icon={<IconAlertCircle size={16} />} title="Cannot start">
                  {startError}
                </Alert>
              )}
              {saveStep === "ask" ? (
                <>
                  <Text size="sm" fw={600}>
                    Save tournament games?
                  </Text>
                  <Text size="xs" c="dimmed">
                    Every finished game is written as its own PGN file in a folder you choose.
                  </Text>
                  <Group justify="flex-end">
                    <Button
                      size="xs"
                      variant="default"
                      loading={validating}
                      onClick={() => void startPendingPlan(pendingPlan)}
                    >
                      No, start now
                    </Button>
                    <Button size="xs" onClick={() => setSaveStep("path")}>
                      Yes, choose folder
                    </Button>
                  </Group>
                </>
              ) : (
                <>
                  <Text size="sm" fw={600}>
                    Tournament folder
                  </Text>
                  <Group align="flex-end" wrap="nowrap">
                    <TextInput
                      size="xs"
                      style={{ flex: 1 }}
                      label="Folder"
                      placeholder={
                        documentDir ? `${documentDir}/engine-tournament` : "/path/to/engine-tournament"
                      }
                      value={savePath}
                      error={saveError || undefined}
                      onChange={(event) => {
                        setSavePath(event.currentTarget.value);
                        setSaveError("");
                      }}
                    />
                    <Button size="xs" variant="light" onClick={() => void browseSavePath()}>
                      Browse…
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
                      Back
                    </Button>
                    <Group gap="xs">
                      <Button size="xs" variant="subtle" onClick={() => setPendingPlan(null)}>
                        Cancel
                      </Button>
                      <Button size="xs" loading={saving} onClick={() => void saveAndStart()}>
                        Save &amp; Start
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
            Close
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
              Start Match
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
                });
                setSaveStep("ask");
                setSaveError("");
              }}
            >
              Start Tournament
            </Button>
          )}
        </Group>
      </Stack>
    </Modal>
  );
}
