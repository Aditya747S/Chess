import {
  ActionIcon,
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
  SimpleGrid,
  Stack,
  Table,
  Text,
  TextInput,
} from "@mantine/core";
import { IconAlertCircle, IconCopy, IconPlus, IconTrash } from "@tabler/icons-react";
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
  type TournamentGameRule,
  type TournamentPairing,
  type TournamentPlan,
  type TournamentTieBreak,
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
function loadOpeningPool(): Promise<string[]> {
  openingPoolPromise ??= fetch(OPENING_POOL_URL)
    .then((response) => {
      if (!response.ok) throw new Error(`${response.status} ${OPENING_POOL_URL}`);
      return response.text();
    })
    .then((text) => text.split(/\r?\n/).map((line) => line.trim()).filter(Boolean))
    .catch((error) => {
      openingPoolPromise = null;
      throw error;
    });
  return openingPoolPromise;
}

function ruleSummary(rule: TournamentGameRule) {
  const variant = variantInfo(rule.variant).shortLabel;
  const tc = `${rule.whiteMinutes}+${rule.blackMinutes}m / +${rule.increment}s`;
  const parts = [variant, tc];
  if (rule.remove !== "none") parts.push(rule.remove);
  if (rule.openingFen) parts.push("opening");
  return parts.join(" · ");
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
  const [doubleRound, setDoubleRound] = useState(true);
  const [minutes, setMinutes] = useState(3);
  const [increment, setIncrement] = useState(2);
  const [customPairings, setCustomPairings] = useState<TournamentPairing[]>([]);
  const [format, setFormat] = useState<TournamentPlan["format"]>("roundRobin");
  const [swissRounds, setSwissRounds] = useState(3);
  const [winPoints, setWinPoints] = useState(1);
  const [drawPoints, setDrawPoints] = useState(0.5);
  const [byePoints, setByePoints] = useState(1);
  const [tieBreaks, setTieBreaks] = useState<TournamentTieBreak[]>(["buchholz", "sonnebornBerger", "directEncounter", "wins"]);
  const [gameRules, setGameRules] = useState<TournamentGameRule[]>([defaultGameRule()]);
  const [openingPoolError, setOpeningPoolError] = useState(false);
  const [drawPath, setDrawPath] = useState<"nextGame" | "armageddon" | "draw">("draw");
  const [pendingPlan, setPendingPlan] = useState<TournamentPlan | null>(null);
  const [saveStep, setSaveStep] = useState<"ask" | "path">("ask");
  const [savePath, setSavePath] = useState("");
  const [saveError, setSaveError] = useState("");
  const [saving, setSaving] = useState(false);
  const [validating, setValidating] = useState(false);
  const [startError, setStartError] = useState("");
  const documentDir = useDocumentDir();

  const participantData = useMemo(
    () => [
      { group: t("EngineEvent.EnginesGroup"), items: localEngines.map((engine) => ({ value: engine.name, label: engine.name })) },
      { group: t("EngineEvent.HumansGroup"), items: humanSlots.map((name) => ({ value: name, label: name })) },
    ],
    [localEngines, humanSlots, t],
  );

  useEffect(() => {
    if (opened) { setPendingPlan(null); setSaveStep("ask"); setSaveError(""); }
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

  const addHuman = () => {
    const name = `Player ${humanSlots.length + 1}`;
    setHumanSlots((old) => [...old, name]);
    if (mode === "tournament") setSelectedNames((old) => [...old, name]);
  };

  const baseSchedule = useMemo(() => {
    if (format === "custom") {
      return customPairings
        .map((pairing, index) => ({ pairing, index }))
        .sort((a, b) => a.pairing.round - b.pairing.round || a.index - b.index)
        .map(({ pairing }, board) => ({ ...pairing, board: board + 1 }));
    }
    if (format === "knockout") return generateKnockoutRound(selectedNames, 1);
    if (format === "swiss") return generateSwissRound(selectedNames, [], 1, { win: winPoints, draw: drawPoints, loss: 0 }).pairings;
    return generateRoundRobinSchedule(selectedNames, doubleRound);
  }, [customPairings, selectedNames, doubleRound, format, winPoints, drawPoints]);

  const schedule = useMemo(
    () => baseSchedule.flatMap((pairing) => gameRules.map((rule, index) => ({ ...pairing, gameNumber: index + 1, rule }))),
    [baseSchedule, gameRules],
  );

  const invalidCustomPairings =
    format === "custom" &&
    customPairings.some((pairing) => !selectedNames.includes(pairing.white) || !selectedNames.includes(pairing.black) || pairing.white === pairing.black);
  const canStartTournament = selectedNames.length >= 2 && gameRules.length > 0 && baseSchedule.length > 0 && !invalidCustomPairings;
  const isEngineName = (name: string | null) => Boolean(name) && localEngines.some((engine) => engine.name === name);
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
            throw new Error(t("EngineEvent.EngineCannotPlayVariant", { engine: engine.name, variant: variantInfo(variant).label }));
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
    if (!path) { setSaveError(t("EngineEvent.ChooseFolderFirst")); return; }
    setSaving(true); setSaveError("");
    try { const target = await resolveSaveTarget(path); await mkdir(target, { recursive: true }); await startPendingPlan(pendingPlan, target); }
    catch (err) { setSaveError(err instanceof Error ? err.message : String(err)); }
    finally { setSaving(false); }
  };
  const browseSavePath = async () => {
    try { const selected = await open({ directory: true, defaultPath: savePath || documentDir }); if (selected) setSavePath(selected); }
    catch (err) { setSaveError(err instanceof Error ? err.message : String(err)); }
  };

  const standings = useMemo(() => computeStandings(selectedNames, schedule), [selectedNames, schedule]);
  const resolveOpponent = (name: string): OpponentSettings | null => {
    const timeControl = { seconds: minutes * 60_000, increment: increment * 1_000 };
    if (humanSlots.includes(name)) return { type: "human", name, timeControl, timeUnit: "m", incrementUnit: "s" };
    const engine = localEngines.find((e) => e.name === name);
    if (!engine) return null;
    return { type: "engine", engine, go: { t: "Time", c: minutes * 60_000 }, timeControl, timeUnit: "m", incrementUnit: "s" };
  };
  const launchPairing = (wName: string, bName: string, label: string, gameRule?: TournamentGameRule) => {
    const white = resolveOpponent(wName); const black = resolveOpponent(bName);
    if (!white || !black) return;
    onStartMatch({ white, black, label, gameRule }); onClose();
  };

  const setRule = (index: number, patch: Partial<TournamentGameRule>) => {
    setGameRules((old) => old.map((rule, i) => (i === index ? { ...rule, ...patch } : rule)));
  };
  const duplicateRule = (index: number) => setGameRules((old) => { const next = [...old]; next.splice(index + 1, 0, { ...old[index] }); return next; });
  const removeRule = (index: number) => setGameRules((old) => (old.length <= 1 ? old : old.filter((_, i) => i !== index)));
  const moveRule = (index: number, dir: -1 | 1) => setGameRules((old) => { const j = index + dir; if (j < 0 || j >= old.length) return old; const next = [...old]; [next[index], next[j]] = [next[j], next[index]]; return next; });

  return (
    <Modal opened={opened} onClose={onClose} title={<Text fw={700} size="md">{mode === "match" ? t("EngineEvent.MatchTitle") : t("EngineEvent.TournamentTitle")}</Text>} size={860} centered padding="lg" styles={{ content: { maxHeight: "calc(100dvh - 2rem)", display: "flex", flexDirection: "column" }, body: { flex: "1 1 auto", minHeight: 0, overflowY: "auto" } }}>
      <Stack gap="md">
        <SegmentedControl fullWidth size="xs" value={mode} onChange={(v) => setMode(v as EngineEventMode)} data={[{ label: t("EngineEvent.MatchTitle"), value: "match" }, { label: t("EngineEvent.TournamentTitle"), value: "tournament" }]} />

        {localEngines.length === 0 && (
          <Alert icon={<IconAlertCircle size={16} />} color="blue" title={t("EngineEvent.NoEngines")}>{t("EngineEvent.NoEnginesDesc")}</Alert>
        )}

        {mode === "match" ? (
          <Paper withBorder p="md" radius="md">
            <Stack gap="sm">
              <Text fw={600} size="sm">{t("EngineEvent.MatchTitle")}</Text>
              <SimpleGrid cols={{ base: 1, sm: 2 }}>
                <Select size="sm" label={t("Fen.White")} value={whiteName} onChange={setWhiteName} data={participantData} />
                <Select size="sm" label={t("Fen.Black")} value={blackName} onChange={setBlackName} data={participantData} />
              </SimpleGrid>
              <SimpleGrid cols={{ base: 1, sm: 2 }}>
                <NumberInput size="sm" label={t("EngineEvent.Minutes")} min={1} max={120} value={minutes} onChange={(v) => setMinutes(typeof v === "number" ? v : 3)} />
                <NumberInput size="sm" label={t("EngineEvent.IncrementSecondsShort")} min={0} max={60} value={increment} onChange={(v) => setIncrement(typeof v === "number" ? v : 2)} />
              </SimpleGrid>
              {whiteName && blackName && !matchHasEngine && <Text size="xs" c="red">{t("EngineEvent.NeedEngine")}</Text>}
              <Group justify="flex-end">
                <Button variant="default" onClick={onClose}>{t("EngineEvent.Close")}</Button>
                <Button disabled={!whiteName || !blackName || !matchHasEngine} onClick={() => whiteName && blackName && launchPairing(whiteName, blackName, `${whiteName} vs ${blackName}`)}>{t("EngineEvent.StartMatch")}</Button>
              </Group>
            </Stack>
          </Paper>
        ) : (
          <Stack gap="md">
            <Paper withBorder p="md" radius="md">
              <Stack gap="sm">
                <Group justify="space-between">
                  <div>
                    <Text fw={600} size="sm">{t("EngineEvent.Participants")}</Text>
                    <Text size="xs" c="dimmed">Choose who plays. Engines and humans can be mixed.</Text>
                  </div>
                  <Group gap="xs">
                    <Badge variant="light">{selectedNames.length} selected</Badge>
                    <Button size="xs" variant="light" onClick={addHuman}>{t("EngineEvent.AddHuman")}</Button>
                  </Group>
                </Group>
                <MultiSelect size="sm" value={selectedNames} onChange={(vals) => { setSelectedNames(vals); setCustomPairings((old) => old.filter((pairing) => vals.includes(pairing.white) && vals.includes(pairing.black))); }} data={participantData} placeholder={t("EngineEvent.SelectParticipants")} />
              </Stack>
            </Paper>

            <Paper withBorder p="md" radius="md">
              <Stack gap="sm">
                <Text fw={600} size="sm">{t("EngineEvent.TournamentFormat")}</Text>
                <SegmentedControl fullWidth value={format} onChange={(v) => { const nextFormat = (v as TournamentPlan["format"]) ?? "roundRobin"; setFormat(nextFormat); if (nextFormat === "custom" && customPairings.length === 0) setCustomPairings(generateRoundRobinSchedule(selectedNames, false)); if (nextFormat === "swiss") setSwissRounds(defaultSwissRounds(selectedNames.length)); setDrawPath(nextFormat === "knockout" ? "armageddon" : "draw"); }} data={[{ value: "roundRobin", label: t("EngineEvent.RoundRobin") }, { value: "knockout", label: t("EngineEvent.Knockout") }, { value: "swiss", label: t("EngineEvent.Swiss") }, { value: "custom", label: t("EngineEvent.CustomPairings") }]} />
                <Text size="xs" c="dimmed">
                  {format === "roundRobin" && "Every participant plays every other participant. Standings decide the winner."}
                  {format === "knockout" && "Losing a match eliminates the player. A tied match can use a tiebreak rule."}
                  {format === "swiss" && "Players are paired by score each round. No rematches when possible."}
                  {format === "custom" && "Define every pairing and round yourself."}
                </Text>
                {format === "roundRobin" && <Checkbox size="sm" label={t("EngineEvent.DoubleRoundRobin")} checked={doubleRound} onChange={(e) => setDoubleRound(e.currentTarget.checked)} />}
                {format === "swiss" && (
                  <SimpleGrid cols={{ base: 1, sm: 3 }}>
                    <NumberInput size="sm" label={t("EngineEvent.SwissRounds")} min={1} max={30} value={swissRounds} onChange={(v) => setSwissRounds(typeof v === "number" ? v : 1)} />
                    <NumberInput size="sm" label={t("EngineEvent.WinPoints")} min={0} max={3} step={0.5} value={winPoints} onChange={(v) => setWinPoints(typeof v === "number" ? v : 1)} />
                    <NumberInput size="sm" label={t("EngineEvent.DrawPoints")} min={0} max={3} step={0.5} value={drawPoints} onChange={(v) => setDrawPoints(typeof v === "number" ? v : 0.5)} />
                  </SimpleGrid>
                )}
                {format === "knockout" && (
                  <Select size="sm" label={t("EngineEvent.IfStillTied")} value={drawPath} onChange={(v) => setDrawPath((v as typeof drawPath) ?? "armageddon")} data={[{ value: "armageddon", label: t("EngineEvent.PlayArmageddon") }, { value: "nextGame", label: t("EngineEvent.PlayNextGame") }, { value: "draw", label: t("EngineEvent.KeepDraw") }]} />
                )}
                {(format === "swiss" || format === "roundRobin") && (
                  <SimpleGrid cols={{ base: 1, sm: 2 }}>
                    <NumberInput size="sm" label="Bye points" min={0} max={3} step={0.5} value={byePoints} onChange={(v) => setByePoints(typeof v === "number" ? v : 1)} />
                    <MultiSelect
                      size="sm"
                      label="Tiebreak order"
                      value={tieBreaks}
                      onChange={(vals) => setTieBreaks(vals.filter((v): v is TournamentTieBreak => ["buchholz","sonnebornBerger","directEncounter","wins","progressive","gamesBlack"].includes(v)))}
                      data={[
                        { value: "buchholz", label: "Buchholz" },
                        { value: "sonnebornBerger", label: "Sonneborn-Berger" },
                        { value: "directEncounter", label: "Direct encounter" },
                        { value: "wins", label: "Wins" },
                        { value: "progressive", label: "Progressive" },
                        { value: "gamesBlack", label: "Games with Black" },
                      ]}
                      placeholder="Select tiebreaks"
                    />
                  </SimpleGrid>
                )}
              </Stack>
            </Paper>

            {format === "custom" && (
              <Paper withBorder p="md" radius="md">
                <Stack gap="sm">
                  <Group justify="space-between">
                    <div>
                      <Text fw={600} size="sm">{t("EngineEvent.PairingsAndRounds")}</Text>
                      <Text size="xs" c="dimmed">Each row is one scheduled match. The game rules below apply to each match in order.</Text>
                    </div>
                    <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} disabled={selectedNames.length < 2} onClick={() => setCustomPairings((old) => [...old, { round: Math.max(1, ...old.map((pairing) => pairing.round), 1), board: old.length + 1, white: selectedNames[0], black: selectedNames[1], result: "*" }])}>{t("EngineEvent.AddPairing")}</Button>
                  </Group>
                  {customPairings.length === 0 ? <Text size="xs" c="dimmed">{t("EngineEvent.AddFixture")}</Text> : customPairings.map((pairing, index) => (
                    <Paper key={index} withBorder p="xs" radius="sm">
                      <Group align="flex-end" gap="xs">
                        <NumberInput size="xs" label={t("EngineEvent.Round")} min={1} max={999} value={pairing.round} w={84} onChange={(value) => setCustomPairings((old) => old.map((item, i) => i === index ? { ...item, round: typeof value === "number" ? value : 1 } : item))} />
                        <Select size="xs" label={t("Fen.White")} value={pairing.white} data={selectedNames.filter((name) => name !== pairing.black).map((name) => ({ value: name, label: name }))} style={{ flex: 1 }} onChange={(value) => setCustomPairings((old) => old.map((item, i) => i === index && value ? { ...item, white: value } : item))} />
                        <Select size="xs" label={t("Fen.Black")} value={pairing.black} data={selectedNames.filter((name) => name !== pairing.white).map((name) => ({ value: name, label: name }))} style={{ flex: 1 }} onChange={(value) => setCustomPairings((old) => old.map((item, i) => i === index && value ? { ...item, black: value } : item))} />
                        <ActionIcon variant="subtle" color="red" onClick={() => setCustomPairings((old) => old.filter((_, i) => i !== index))}><IconTrash size={16} /></ActionIcon>
                      </Group>
                    </Paper>
                  ))}
                  {invalidCustomPairings && <Text size="xs" c="red">{t("EngineEvent.FixtureNeedsTwo")}</Text>}
                </Stack>
              </Paper>
            )}

            <Paper withBorder p="md" radius="md">
              <Stack gap="sm">
                <Group justify="space-between">
                  <div>
                    <Text fw={600} size="sm">{t("EngineEvent.GameRules")}</Text>
                    <Text size="xs" c="dimmed">Each rule is one game in every match. Add rules to make a match multi-game (game 1, game 2, ...).</Text>
                  </div>
                  <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => setGameRules((old) => [...old, defaultGameRule()])}>{t("EngineEvent.AddGameRule")}</Button>
                </Group>
                {gameRules.map((rule, index) => (
                  <Paper key={index} withBorder p="sm" radius="sm">
                    <Stack gap="xs">
                      <Group justify="space-between">
                        <Group gap="xs">
                          <Badge variant="light">Game {index + 1}</Badge>
                          <Text size="xs" c="dimmed">{ruleSummary(rule)}</Text>
                        </Group>
                        <Group gap={4}>
                          <ActionIcon variant="subtle" onClick={() => moveRule(index, -1)} disabled={index === 0} title="Move up">↑</ActionIcon>
                          <ActionIcon variant="subtle" onClick={() => moveRule(index, 1)} disabled={index === gameRules.length - 1} title="Move down">↓</ActionIcon>
                          <ActionIcon variant="subtle" onClick={() => duplicateRule(index)} title="Duplicate"><IconCopy size={15} /></ActionIcon>
                          <ActionIcon variant="subtle" color="red" onClick={() => removeRule(index)} disabled={gameRules.length <= 1} title="Remove"><IconTrash size={15} /></ActionIcon>
                        </Group>
                      </Group>
                      <SimpleGrid cols={{ base: 1, sm: 2, md: 4 }}>
                        <Select size="xs" label={t("EngineEvent.Variant")} value={rule.variant} data={VARIANTS.map((item) => ({ value: item.key, label: item.label }))} onChange={(v) => setRule(index, { variant: ((v as VariantKey | null) ?? "standard"), openingFen: ((v as VariantKey | null) ?? "standard") === "standard" ? rule.openingFen : undefined, remove: ((v as VariantKey | null) === "standard" || (v as VariantKey | null) === "chess960") ? rule.remove : "none" })} />
                        <Select size="xs" label={t("EngineEvent.RemovePieceFrom")} disabled={rule.variant !== "standard" && rule.variant !== "chess960"} value={rule.remove} data={[{ value: "none", label: t("EngineEvent.NoHandicap") }, { value: "whitePawn", label: t("EngineEvent.WhitePawn") }, { value: "whiteKnight", label: t("EngineEvent.WhiteKnight") }, { value: "blackPawn", label: t("EngineEvent.BlackPawn") }, { value: "blackKnight", label: t("EngineEvent.BlackKnight") }]} onChange={(v) => setRule(index, { remove: (v as TournamentGameRule["remove"]) ?? "none" })} />
                        <NumberInput size="xs" label={t("EngineEvent.WhiteMinutes")} min={1} max={180} value={rule.whiteMinutes} onChange={(v) => setRule(index, { whiteMinutes: typeof v === "number" ? v : 3 })} />
                        <NumberInput size="xs" label={t("EngineEvent.BlackMinutes")} min={1} max={180} value={rule.blackMinutes} onChange={(v) => setRule(index, { blackMinutes: typeof v === "number" ? v : 3 })} />
                      </SimpleGrid>
                      <SimpleGrid cols={{ base: 1, sm: 2 }}>
                        <NumberInput size="xs" label={t("EngineEvent.IncrementSeconds")} min={0} max={60} value={rule.increment} onChange={(v) => setRule(index, { increment: typeof v === "number" ? v : 0 })} />
                        <Group align="flex-end" gap="xs">
                          <Checkbox size="xs" label={t("EngineEvent.RandomOpening", "Random opening")} checked={Boolean(rule.openingFen)} disabled={rule.variant !== "standard"} onChange={(event) => { if (!event.currentTarget.checked) { setRule(index, { openingFen: undefined }); return; } setOpeningPoolError(false); void loadOpeningPool().then((fens) => setRule(index, { openingFen: fens[Math.floor(Math.random() * fens.length)] })).catch(() => setOpeningPoolError(true)); }} />
                          {rule.openingFen && <Button size="compact-xs" variant="subtle" onClick={() => void loadOpeningPool().then((fens) => setRule(index, { openingFen: fens[Math.floor(Math.random() * fens.length)] })).catch(() => setOpeningPoolError(true))}>Reroll</Button>}
                          {rule.openingFen && <Button size="compact-xs" variant="subtle" color="red" onClick={() => setRule(index, { openingFen: undefined })}>Clear</Button>}
                        </Group>
                      </SimpleGrid>
                      {rule.openingFen && <Text size="xs" c="dimmed" lineClamp={1}>FEN: {rule.openingFen}</Text>}
                      {openingPoolError && <Text size="xs" c="red">{t("EngineEvent.RandomOpeningUnavailable", "The opening pool is not available in this build.")}</Text>}
                    </Stack>
                  </Paper>
                ))}
              </Stack>
            </Paper>

            <Paper withBorder p="md" radius="md">
              <Stack gap="sm">
                <Group justify="space-between">
                  <div>
                    <Text fw={600} size="sm">Schedule preview</Text>
                    <Text size="xs" c="dimmed">Every game that will be played, in order. Each match uses the game rules above.</Text>
                  </div>
                  <Group gap="xs">
                    <Badge variant="light">{baseSchedule.length} matches</Badge>
                    <Badge variant="light" color="teal">{schedule.length} games</Badge>
                  </Group>
                </Group>
                {schedule.length === 0 ? (
                  <Text size="xs" c="dimmed">Select at least 2 participants to generate a schedule.</Text>
                ) : (
                  <ScrollArea h={260} offsetScrollbars scrollbarSize={6}>
                    <Table striped highlightOnHover fz="xs">
                      <Table.Thead>
                        <Table.Tr>
                          <Table.Th>#</Table.Th>
                          <Table.Th>{t("EngineEvent.Rd")}</Table.Th>
                          <Table.Th>{t("EngineEvent.Game")}</Table.Th>
                          <Table.Th>{t("Fen.White")}</Table.Th>
                          <Table.Th>{t("Fen.Black")}</Table.Th>
                          <Table.Th>Rule</Table.Th>
                        </Table.Tr>
                      </Table.Thead>
                      <Table.Tbody>
                        {schedule.map((p, idx) => (
                          <Table.Tr key={`${p.round}-${p.board}-${idx}`}>
                            <Table.Td>{idx + 1}</Table.Td>
                            <Table.Td>{p.round}</Table.Td>
                            <Table.Td>{p.gameNumber}</Table.Td>
                            <Table.Td>{p.white}</Table.Td>
                            <Table.Td>{p.black}</Table.Td>
                            <Table.Td>{ruleSummary(p.rule)}</Table.Td>
                          </Table.Tr>
                        ))}
                      </Table.Tbody>
                    </Table>
                  </ScrollArea>
                )}
              </Stack>
            </Paper>

            {pendingPlan && (
              <Paper withBorder p="md" radius="md">
                <Stack gap="sm">
                  <Text fw={600} size="sm">{t("EngineEvent.SaveGames")}</Text>
                  <Text size="xs" c="dimmed">{t("EngineEvent.SaveGamesDesc")}</Text>
                  {saveStep === "ask" ? (
                    <Group justify="space-between">
                      <Button size="xs" variant="subtle" onClick={() => setPendingPlan(null)}>{t("Common.Cancel")}</Button>
                      <Group gap="xs">
                        <Button size="xs" variant="default" loading={validating} onClick={() => void startPendingPlan(pendingPlan, null)}>{t("EngineEvent.SkipSave")}</Button>
                        <Button size="xs" onClick={() => { setSavePath(""); setSaveError(""); setSaveStep("path"); }}>{t("EngineEvent.ChooseFolder")}</Button>
                      </Group>
                    </Group>
                  ) : (
                    <Stack gap="xs">
                      <Group gap="xs" align="flex-end">
                        <TextInput size="xs" style={{ flex: 1 }} label={t("EngineEvent.FolderPath")} value={savePath} onChange={(e) => setSavePath(e.currentTarget.value)} />
                        <Button size="xs" variant="light" onClick={() => void browseSavePath()}>{t("Common.Browse")}</Button>
                      </Group>
                      {saveError && <Text size="xs" c="red">{saveError}</Text>}
                      <Group justify="space-between">
                        <Button size="xs" variant="subtle" onClick={() => setSaveStep("ask")}>{t("Common.Back")}</Button>
                        <Group gap="xs">
                          <Button size="xs" variant="subtle" onClick={() => setPendingPlan(null)}>{t("Common.Cancel")}</Button>
                          <Button size="xs" loading={saving} onClick={() => void saveAndStart()}>{t("EngineEvent.SaveStart")}</Button>
                        </Group>
                      </Group>
                    </Stack>
                  )}
                </Stack>
              </Paper>
            )}

            {startError && <Text size="xs" c="red">{startError}</Text>}
            {invalidCustomPairings && <Text size="xs" c="red">{t("EngineEvent.FixtureNeedsTwo")}</Text>}

            <Group justify="space-between">
              <Text size="xs" c="dimmed">{standings.length} participants · {baseSchedule.length} matches · {schedule.length} games</Text>
              <Group>
                <Button variant="default" onClick={onClose}>{t("EngineEvent.Close")}</Button>
                <Button disabled={!canStartTournament || pendingPlan !== null} onClick={() => { setPendingPlan({ format, engines: selectedNames, humanPlayers: selectedNames.filter((name) => humanSlots.includes(name)), doubleRound, pairings: baseSchedule, gameRules, drawPath: format === "knockout" ? drawPath : "draw", ...(format === "swiss" ? { rounds: swissRounds, points: { win: winPoints, draw: drawPoints, loss: 0 }, tieBreaks, byePoints } : format === "roundRobin" ? { points: { win: winPoints, draw: drawPoints, loss: 0 }, tieBreaks, byePoints } : {}) }); setSaveStep("ask"); setSaveError(""); }}>{t("EngineEvent.StartTournament")}</Button>
              </Group>
            </Group>
          </Stack>
        )}
      </Stack>
    </Modal>
  );
}
