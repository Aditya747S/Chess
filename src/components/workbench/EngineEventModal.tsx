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
import { save } from "@tauri-apps/plugin-dialog";
import { exists, readTextFile, writeTextFile } from "@tauri-apps/plugin-fs";
import { useAtomValue } from "jotai";
import { useEffect, useMemo, useState } from "react";
import { enginesAtom } from "@/state/atoms";
import { useDocumentDir } from "@/utils/directories";
import type { LocalEngine } from "@/utils/engines";
import {
  computeStandings,
  createTournamentPgnHeader,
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
    white: LocalEngine;
    black: LocalEngine;
    minutes: number;
    increment: number;
    label: string;
    gameRule?: TournamentGameRule;
  }) => void;
  onStartTournament: (plan: TournamentPlan, filePath?: string | null) => void;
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
    if (localEngines.length > 0 && !whiteName) {
      setWhiteName(localEngines[0].name);
      setBlackName((localEngines[1] ?? localEngines[0]).name);
      setSelectedNames(localEngines.map((e) => e.name));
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

  const startPendingPlan = (plan: TournamentPlan, filePath: string | null = null) => {
    onStartTournament(plan, filePath);
    setPendingPlan(null);
  };

  const resolveSaveTarget = async (path: string) => {
    if (await isAbsolute(path)) return path;
    if (!documentDir) throw new Error("Enter an absolute file path.");
    return resolve(documentDir, path);
  };

  const saveAndStart = async () => {
    if (!pendingPlan) return;
    const path = savePath.trim();
    if (!path) {
      setSaveError("Choose a file location first.");
      return;
    }
    setSaving(true);
    setSaveError("");
    try {
      const target = await resolveSaveTarget(path);
      const header = createTournamentPgnHeader(pendingPlan);
      const existing = (await exists(target)) ? await readTextFile(target) : "";
      await writeTextFile(
        target,
        existing.trim() ? `${existing.trimEnd()}\n\n${header}` : header,
      );
      startPendingPlan(pendingPlan, target);
    } catch (err) {
      setSaveError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const browseSavePath = async () => {
    try {
      const selected = await save({ defaultPath: savePath || "engine-tournament.pgn" });
      if (selected) setSavePath(selected);
    } catch (err) {
      setSaveError(err instanceof Error ? err.message : String(err));
    }
  };

  const standings = useMemo(
    () => computeStandings(selectedNames, schedule),
    [selectedNames, schedule],
  );

  const launchPairing = (
    wName: string,
    bName: string,
    label: string,
    gameRule?: TournamentGameRule,
  ) => {
    const w = localEngines.find((e) => e.name === wName);
    const b = localEngines.find((e) => e.name === bName);
    if (!w || !b) return;
    onStartMatch({ white: w, black: b, minutes, increment, label, gameRule });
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

        {localEngines.length === 0 && (
          <Alert icon={<IconAlertCircle size={16} />} color="blue" title="No local UCI engines">
            Add at least one local UCI engine in the Engines manager to run real engine matches or
            tournaments.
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
          <Group grow>
            <Select
              size="sm"
              label="White Engine"
              value={whiteName}
              onChange={setWhiteName}
              data={localEngines.map((e) => ({ value: e.name, label: e.name }))}
            />
            <Select
              size="sm"
              label="Black Engine"
              value={blackName}
              onChange={setBlackName}
              data={localEngines.map((e) => ({ value: e.name, label: e.name }))}
            />
          </Group>
        ) : (
          <Stack gap="sm">
            <MultiSelect
              size="sm"
              label="Tournament engines"
              value={selectedNames}
              onChange={(vals) => {
                setSelectedNames(vals);
                setCustomPairings((old) =>
                  old.filter(
                    (pairing) => vals.includes(pairing.white) && vals.includes(pairing.black),
                  ),
                );
              }}
              data={localEngines.map((e) => ({ value: e.name, label: e.name }))}
              placeholder="Select 2 or more engines…"
            />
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
                          label="Position"
                          value={rule.variant}
                          data={[
                            { value: "standard", label: "Standard chess" },
                            { value: "chess960", label: "Chess960" },
                          ]}
                          onChange={(v) =>
                            setGameRules((old) =>
                              old.map((x, i) =>
                                i === index
                                  ? {
                                      ...x,
                                      variant: (v as TournamentGameRule["variant"]) ?? "standard",
                                    }
                                  : x,
                              ),
                            )
                          }
                        />
                        <Select
                          size="xs"
                          label="Remove a piece from"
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
                            {p.rule.variant === "chess960" ? "960" : "Standard"}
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
              {saveStep === "ask" ? (
                <>
                  <Text size="sm" fw={600}>
                    Save this tournament?
                  </Text>
                  <Text size="xs" c="dimmed">
                    A PGN file that keeps the full plan and receives every finished game.
                  </Text>
                  <Group justify="flex-end">
                    <Button
                      size="xs"
                      variant="default"
                      onClick={() => startPendingPlan(pendingPlan)}
                    >
                      No, start now
                    </Button>
                    <Button size="xs" onClick={() => setSaveStep("path")}>
                      Yes, choose file
                    </Button>
                  </Group>
                </>
              ) : (
                <>
                  <Text size="sm" fw={600}>
                    Tournament file
                  </Text>
                  <Group align="flex-end" wrap="nowrap">
                    <TextInput
                      size="xs"
                      style={{ flex: 1 }}
                      label="Location"
                      placeholder={
                        documentDir
                          ? `${documentDir}/engine-tournament.pgn`
                          : "/path/to/engine-tournament.pgn"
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
              disabled={!whiteName || !blackName || localEngines.length === 0}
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
              disabled={!canStartTournament || localEngines.length < 2 || pendingPlan !== null}
              onClick={() => {
                setPendingPlan({
                  format,
                  engines: selectedNames,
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
