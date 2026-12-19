import {
  Alert,
  Badge,
  Button,
  Checkbox,
  Divider,
  Group,
  Modal,
  NumberInput,
  Paper,
  Progress,
  SegmentedControl,
  Select,
  SimpleGrid,
  Stack,
  Text,
} from "@mantine/core";
import { notifications } from "@mantine/notifications";
import {
  IconAlertTriangle,
  IconClock,
  IconCpu,
  IconDatabase,
  IconPlayerPlay,
  IconPlayerStop,
  IconShieldCheck,
} from "@tabler/icons-react";
import { useAtom, useAtomValue } from "jotai";
import { useEffect, useMemo, useRef, useState } from "react";
import { mutate } from "swr";
import { commands, type NormalizedGame } from "@/bindings";
import { enginesAtom } from "@/state/atoms";
import { datasetAnalysisOpenAtom } from "@/state/workbench";
import { parsePGN } from "@/utils/chess";
import {
  buildEngineUciOptions,
  type DatasetGoMode,
  detectSystemResources,
  estimateDatasetAnalysisTime,
  extractMainlineUcisFromRoot,
  formatDuration,
  formatRam,
  injectAnalysisIntoGamePgn,
  isGameAnalyzed,
  type SystemResources,
  validateAnalysisResources,
} from "@/utils/datasetAnalysis";
import { getDatabases, query_games } from "@/utils/db";
import type { LocalEngine } from "@/utils/engines";

interface ScannedDataset {
  file: string;
  title: string;
  totalGames: number;
  alreadyAnalyzed: number;
  avgPlies: number;
  games: NormalizedGame[];
}

export function DatasetAnalysisModal() {
  const [opened, setOpened] = useAtom(datasetAnalysisOpenAtom);
  const engines = useAtomValue(enginesAtom);
  const localEngines = useMemo(
    () => (engines ?? []).filter((e): e is LocalEngine => e.type === "local"),
    [engines],
  );

  const [resources, setResources] = useState<SystemResources>({
    cpuCores:
      typeof navigator !== "undefined" && navigator.hardwareConcurrency
        ? navigator.hardwareConcurrency
        : 4,
    totalRamMb: 8192,
    usableRamMb: 6553,
    source: "browser",
  });
  const [databases, setDatabases] = useState<
    { value: string; label: string; gameCount: number }[]
  >([]);
  const [selectedDb, setSelectedDb] = useState<string>("");
  const [scanned, setScanned] = useState<ScannedDataset | null>(null);
  const [scanning, setScanning] = useState(false);

  const [engineId, setEngineId] = useState<string>("");
  const [goType, setGoType] = useState<"Time" | "Depth">("Time");
  const [goValue, setGoValue] = useState<number>(300);
  const [coresPerAnalysis, setCoresPerAnalysis] = useState<number>(1);
  const [ramPerAnalysisMb, setRamPerAnalysisMb] = useState<number>(256);
  const [parallelAnalyses, setParallelAnalyses] = useState<number>(2);
  const [skipAlreadyAnalyzed, setSkipAlreadyAnalyzed] = useState<boolean>(true);
  const [annotateVariations, setAnnotateVariations] = useState<boolean>(true);

  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState({
    total: 0,
    completed: 0,
    skipped: 0,
    failed: 0,
    currentLabel: "",
    elapsedSec: 0,
  });
  const cancelRef = useRef(false);
  const activeJobIdsRef = useRef<Set<string>>(new Set());
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    if (!opened) return;
    detectSystemResources().then((sys) => {
      setResources(sys);
      setParallelAnalyses((prev) => Math.max(1, Math.min(prev, Math.max(1, sys.cpuCores - 1))));
      setCoresPerAnalysis((prev) => Math.max(1, Math.min(prev, sys.cpuCores)));
    });
    getDatabases()
      .then((list) => {
        const mapped = list
          .filter((d) => d.type === "success")
          .map((d) => ({
            value: d.file,
            label: `${d.title} (${d.game_count.toLocaleString()} games)`,
            gameCount: d.game_count,
          }));
        setDatabases(mapped);
        if (mapped.length > 0) {
          setSelectedDb((prev) => (mapped.some((m) => m.value === prev) ? prev : mapped[0].value));
        }
      })
      .catch(() => {
        setDatabases([]);
      });
  }, [opened]);

  useEffect(() => {
    if (localEngines.length > 0 && !localEngines.some((e) => e.id === engineId)) {
      setEngineId(localEngines[0].id);
    }
  }, [localEngines, engineId]);

  useEffect(() => {
    if (!opened || !selectedDb) {
      setScanned(null);
      return;
    }
    let cancelled = false;
    setScanning(true);
    const dbMeta = databases.find((d) => d.value === selectedDb);
    const pageSize = 500;

    (async () => {
      try {
        const allGames: NormalizedGame[] = [];
        let page = 1;
        let total = dbMeta?.gameCount ?? 0;

        while (true) {
          const res = await query_games(selectedDb, {
            options: {
              page,
              pageSize,
              skipCount: page > 1,
              sort: "id",
              direction: "asc",
            },
          });
          if (cancelled) return;
          if (page === 1 && res.count !== null) total = res.count;
          allGames.push(...res.data);
          if (res.data.length < pageSize || allGames.length >= total) break;
          page += 1;
        }

        let alreadyAnalyzed = 0;
        let totalPlies = 0;
        for (const g of allGames) {
          if (isGameAnalyzed(g.moves)) alreadyAnalyzed += 1;
          totalPlies += g.ply_count ?? 70;
        }
        const avgPlies = allGames.length > 0 ? Math.round(totalPlies / allGames.length) : 70;

        if (!cancelled) {
          setScanned({
            file: selectedDb,
            title: dbMeta?.label ?? selectedDb,
            totalGames: allGames.length,
            alreadyAnalyzed,
            avgPlies: Math.max(10, avgPlies),
            games: allGames,
          });
        }
      } catch {
        if (!cancelled) setScanned(null);
      } finally {
        if (!cancelled) setScanning(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [opened, selectedDb, databases]);

  const goMode: DatasetGoMode = useMemo(
    () =>
      goType === "Depth"
        ? { t: "Depth", c: Math.max(1, Math.min(40, Math.floor(goValue || 14))) }
        : { t: "Time", c: Math.max(50, Math.floor(goValue || 300)) },
    [goType, goValue],
  );

  const feasibility = useMemo(
    () =>
      validateAnalysisResources(
        { coresPerAnalysis, ramPerAnalysisMb, parallelAnalyses },
        resources,
      ),
    [coresPerAnalysis, ramPerAnalysisMb, parallelAnalyses, resources],
  );

  const gamesToAnalyzeCount = useMemo(() => {
    if (!scanned) return 0;
    return skipAlreadyAnalyzed
      ? Math.max(0, scanned.totalGames - scanned.alreadyAnalyzed)
      : scanned.totalGames;
  }, [scanned, skipAlreadyAnalyzed]);

  const estimate = useMemo(
    () =>
      estimateDatasetAnalysisTime(
        gamesToAnalyzeCount,
        scanned?.avgPlies ?? 70,
        goMode,
        parallelAnalyses,
        coresPerAnalysis,
      ),
    [gamesToAnalyzeCount, scanned?.avgPlies, goMode, parallelAnalyses, coresPerAnalysis],
  );

  const selectedEngine = localEngines.find((e) => e.id === engineId);
  const canStart =
    !running &&
    !scanning &&
    Boolean(scanned) &&
    gamesToAnalyzeCount > 0 &&
    Boolean(selectedEngine) &&
    feasibility.ok;

  const stopAnalysis = () => {
    cancelRef.current = true;
    for (const id of activeJobIdsRef.current) {
      commands.cancelAnalysis(id).catch(() => {});
    }
  };

  useEffect(() => {
    return () => {
      if (timerRef.current) window.clearInterval(timerRef.current);
    };
  }, []);

  const startBatchAnalysis = async () => {
    if (!scanned || !selectedEngine || !feasibility.ok) return;

    const queue = scanned.games.filter((g) => !(skipAlreadyAnalyzed && isGameAnalyzed(g.moves)));
    const skippedCount = scanned.games.length - queue.length;
    if (queue.length === 0) {
      notifications.show({
        title: "Nothing to analyze",
        message: "All games in this dataset already have stored engine evaluations.",
        color: "teal",
      });
      return;
    }

    cancelRef.current = false;
    activeJobIdsRef.current.clear();
    const startMs = Date.now();
    setRunning(true);
    setProgress({
      total: queue.length,
      completed: 0,
      skipped: skippedCount,
      failed: 0,
      currentLabel: "Starting workers...",
      elapsedSec: 0,
    });

    timerRef.current = window.setInterval(() => {
      setProgress((prev) => ({ ...prev, elapsedSec: Math.floor((Date.now() - startMs) / 1000) }));
    }, 1000);

    const uciOptions = buildEngineUciOptions(
      selectedEngine.settings,
      coresPerAnalysis,
      ramPerAnalysisMb,
    );

    let nextIndex = 0;
    let completed = 0;
    let newlyAnalyzed = 0;
    let skipped = skippedCount;
    let failed = 0;

    const workerCount = Math.min(Math.max(1, Math.floor(parallelAnalyses)), queue.length);
    // Serialize only the fast DB write step while keeping engine analysis fully parallel.
    let activeWriteTail: Promise<unknown> = Promise.resolve();
    const safeEnqueueWrite = <T,>(fn: () => Promise<T>): Promise<T> => {
      const next = activeWriteTail.then(fn, fn);
      activeWriteTail = next.then(
        () => undefined,
        () => undefined,
      );
      return next;
    };

    const runWorker = async (workerId: number) => {
      while (!cancelRef.current) {
        const idx = nextIndex++;
        if (idx >= queue.length) break;

        const game = queue[idx];
        const jobId = `dataset_${workerId}_${game.id}_${Date.now()}`;
        const label = `${game.white || "?"} vs ${game.black || "?"} (#${game.id})`;

        setProgress((prev) => ({ ...prev, currentLabel: label }));
        activeJobIdsRef.current.add(jobId);

        try {
          const parsed = await parsePGN(game.moves, game.fen);
          const ucis = extractMainlineUcisFromRoot(parsed.root);
          if (ucis.length === 0) {
            skipped += 1;
            setProgress((prev) => ({ ...prev, skipped }));
            continue;
          }

          const res = await commands.analyzeGame(
            jobId,
            selectedEngine.path,
            goMode,
            {
              annotateNovelties: false,
              fen: parsed.root.fen,
              referenceDb: null,
              reversed: true,
              moves: ucis,
            },
            uciOptions,
          );

          if (cancelRef.current) break;

          if (res.status === "ok" && res.data.length > 0) {
            const updatedPgn = await injectAnalysisIntoGamePgn(game, res.data, {
              showVariations: annotateVariations,
            });
            const writeRes = await safeEnqueueWrite(() =>
              commands.writeDbGame(scanned.file, game.id, updatedPgn),
            );
            if (writeRes.status === "ok") {
              completed += 1;
              if (!isGameAnalyzed(game.moves)) newlyAnalyzed += 1;
            } else {
              failed += 1;
            }
          } else {
            failed += 1;
          }
        } catch {
          failed += 1;
        } finally {
          activeJobIdsRef.current.delete(jobId);
          setProgress((prev) => ({ ...prev, completed, failed }));
        }
      }
    };

    try {
      await Promise.all(Array.from({ length: workerCount }, (_, i) => runWorker(i + 1)));
    } finally {
      if (timerRef.current) {
        window.clearInterval(timerRef.current);
        timerRef.current = null;
      }
      setRunning(false);
      // Revalidate database table & Insights SWR caches so newly saved accuracy shows immediately.
      void mutate(
        (key) => Array.isArray(key) && (key[0] === "games" || key[0] === "database-insights-games") && key[1] === scanned.file,
      );
      setScanned((prev) =>
        prev
          ? {
              ...prev,
              alreadyAnalyzed: Math.min(prev.totalGames, prev.alreadyAnalyzed + newlyAnalyzed),
            }
          : prev,
      );
      notifications.show({
        title: cancelRef.current ? "Dataset analysis cancelled" : "Dataset analysis complete",
        message: `Saved ${completed} analyzed game${completed === 1 ? "" : "s"}${
          failed > 0 ? `, ${failed} failed` : ""
        }. Existing & completed analyses remain saved permanently in the database.`,
        color: cancelRef.current ? "yellow" : "green",
      });
    }
  };

  const progressPct =
    progress.total > 0 ? Math.round(((progress.completed + progress.failed) / progress.total) * 100) : 0;

  return (
    <Modal
      opened={opened}
      onClose={() => {
        if (running) return;
        setOpened(false);
      }}
      closeOnClickOutside={!running}
      closeOnEscape={!running}
      title={
        <Group gap="xs">
          <IconDatabase size={18} />
          <Text fw={700}>Analyze Entire Dataset</Text>
          {resources.source === "tauri" ? (
            <Badge size="xs" variant="light" color="blue">
              {resources.cpuCores} cores · {formatRam(resources.totalRamMb)} RAM
            </Badge>
          ) : (
            <Badge size="xs" variant="light" color="gray">
              Browser est. {resources.cpuCores} cores · {formatRam(resources.totalRamMb)} RAM
            </Badge>
          )}
        </Group>
      }
      size="lg"
    >
      <Stack gap="sm">
        {/* Dataset & Engine Selection */}
        <SimpleGrid cols={2} spacing="sm">
          <Select
            label="Dataset / Database"
            placeholder={
              databases.length === 0 ? "No local databases found" : "Select database"
            }
            data={databases}
            value={selectedDb || null}
            onChange={(v) => setSelectedDb(v ?? "")}
            disabled={running}
          />
          <Select
            label="Analysis Engine"
            placeholder={
              localEngines.length === 0 ? "Add a local engine first" : "Select engine"
            }
            data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
            value={engineId || null}
            onChange={(v) => setEngineId(v ?? "")}
            disabled={running}
          />
        </SimpleGrid>

        {/* Dataset Summary */}
        {scanned ? (
          <Paper withBorder p="xs" radius="md">
            <Group justify="space-between" wrap="wrap" gap="xs">
              <Group gap="md">
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    Total Games
                  </Text>
                  <Text size="sm" fw={700}>
                    {scanned.totalGames.toLocaleString()}
                  </Text>
                </div>
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    Already Analyzed
                  </Text>
                  <Text size="sm" fw={700} c="teal">
                    {scanned.alreadyAnalyzed.toLocaleString()}
                  </Text>
                </div>
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    To Analyze
                  </Text>
                  <Text size="sm" fw={700} c="blue">
                    {gamesToAnalyzeCount.toLocaleString()}
                  </Text>
                </div>
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    Avg Plies / Game
                  </Text>
                  <Text size="sm" fw={700}>
                    {scanned.avgPlies}
                  </Text>
                </div>
              </Group>
            </Group>
          </Paper>
        ) : (
          <Alert color="blue" variant="light" icon={<IconDatabase size={16} />}>
            {scanning
              ? "Scanning dataset games and checking existing evaluations..."
              : databases.length === 0
                ? "Local databases and UCI engines are only accessible in the desktop app. Resource validation and time estimates still work live below."
                : "Select a database to inspect how many games need analysis."}
          </Alert>
        )}

        {/* Depth / Time Control */}
        <Group align="flex-end" gap="sm">
          <Stack gap={4} style={{ flex: 1 }}>
            <Text size="xs" fw={600}>
              Analysis Mode
            </Text>
            <SegmentedControl
              size="xs"
              value={goType}
              onChange={(v) => {
                const next = v as "Time" | "Depth";
                setGoType(next);
                setGoValue(next === "Depth" ? 14 : 300);
              }}
              disabled={running}
              data={[
                { value: "Time", label: "Time per move (ms)" },
                { value: "Depth", label: "Fixed Depth" },
              ]}
            />
          </Stack>
          <NumberInput
            label={goType === "Depth" ? "Depth (plies)" : "Time / move (ms)"}
            value={goValue}
            onChange={(v) => setGoValue(Number(v) || (goType === "Depth" ? 14 : 300))}
            min={goType === "Depth" ? 1 : 50}
            max={goType === "Depth" ? 40 : 60000}
            step={goType === "Depth" ? 1 : 50}
            w={160}
            disabled={running}
          />
        </Group>

        <Divider label="Hardware Allocation & Parallelism" labelPosition="left" />

        <SimpleGrid cols={3} spacing="sm">
          <NumberInput
            label="Cores / analysis"
            description="UCI Threads"
            value={coresPerAnalysis}
            onChange={(v) => setCoresPerAnalysis(Math.max(1, Number(v) || 1))}
            min={1}
            max={Math.max(1, resources.cpuCores * 2)}
            disabled={running}
          />
          <NumberInput
            label="RAM / analysis (MB)"
            description="UCI Hash table"
            value={ramPerAnalysisMb}
            onChange={(v) => setRamPerAnalysisMb(Math.max(16, Number(v) || 16))}
            min={16}
            max={65536}
            step={64}
            disabled={running}
          />
          <NumberInput
            label="Parallel analyses"
            description="Concurrent engines"
            value={parallelAnalyses}
            onChange={(v) => setParallelAnalyses(Math.max(1, Number(v) || 1))}
            min={1}
            max={Math.max(1, resources.cpuCores * 2)}
            disabled={running}
          />
        </SimpleGrid>

        {/* Live Resource Feasibility Meters */}
        <Paper withBorder p="xs" radius="md">
          <Stack gap={6}>
            <div>
              <Group justify="space-between" mb={2}>
                <Group gap={5}>
                  <IconCpu size={14} />
                  <Text size="xs" fw={600}>
                    Total CPU Cores
                  </Text>
                </Group>
                <Text
                  size="xs"
                  fw={600}
                  c={
                    feasibility.totalCoresRequested > resources.cpuCores
                      ? "red"
                      : feasibility.cpuUtilizationPct >= 100
                        ? "orange"
                        : "teal"
                  }
                >
                  {feasibility.totalCoresRequested} / {resources.cpuCores} cores (
                  {feasibility.cpuUtilizationPct}%)
                </Text>
              </Group>
              <Progress
                value={Math.min(100, feasibility.cpuUtilizationPct)}
                color={
                  feasibility.totalCoresRequested > resources.cpuCores
                    ? "red"
                    : feasibility.cpuUtilizationPct >= 100
                      ? "orange"
                      : "blue"
                }
                size="sm"
              />
            </div>

            <div>
              <Group justify="space-between" mb={2}>
                <Text size="xs" fw={600}>
                  Total RAM (Hash)
                </Text>
                <Text
                  size="xs"
                  fw={600}
                  c={
                    feasibility.totalRamRequestedMb > resources.usableRamMb
                      ? "red"
                      : feasibility.ramUtilizationPct > 75
                        ? "orange"
                        : "teal"
                  }
                >
                  {formatRam(feasibility.totalRamRequestedMb)} /{" "}
                  {formatRam(resources.usableRamMb)} usable ({feasibility.ramUtilizationPct}%)
                </Text>
              </Group>
              <Progress
                value={Math.min(100, feasibility.ramUtilizationPct)}
                color={
                  feasibility.totalRamRequestedMb > resources.usableRamMb
                    ? "red"
                    : feasibility.ramUtilizationPct > 75
                      ? "orange"
                      : "teal"
                }
                size="sm"
              />
            </div>
          </Stack>
        </Paper>

        {/* Feasibility Errors / Warnings */}
        {feasibility.errors.map((err) => (
          <Alert key={err} color="red" variant="light" icon={<IconAlertTriangle size={16} />}>
            {err}
          </Alert>
        ))}
        {feasibility.ok &&
          feasibility.warnings.map((warn) => (
            <Alert key={warn} color="orange" variant="light" icon={<IconAlertTriangle size={16} />}>
              {warn}
            </Alert>
          ))}

        {/* Estimated Time Card */}
        <Paper
          withBorder
          p="xs"
          radius="md"
          style={{ background: "var(--ui-surface-subtle)" }}
        >
          <Group justify="space-between" align="center">
            <Group gap="xs">
              <IconClock size={18} />
              <div>
                <Text size="xs" c="dimmed" fw={600}>
                  Estimated Analysis Time
                </Text>
                <Text size="xs" c="dimmed">
                  {gamesToAnalyzeCount > 0
                    ? `${estimate.totalPositions.toLocaleString()} positions · ~${estimate.perGameSeconds.toFixed(1)}s/game across ${parallelAnalyses} worker${parallelAnalyses === 1 ? "" : "s"}`
                    : "Select a dataset with unanalyzed games"}
                </Text>
              </div>
            </Group>
            <Text size="lg" fw={700} c="blue">
              {gamesToAnalyzeCount > 0 ? `~${estimate.formatted}` : "—"}
            </Text>
          </Group>
        </Paper>

        {/* Persistence Options */}
        <Stack gap={6}>
          <Checkbox
            label="Skip already analyzed games (keep existing reports forever)"
            checked={skipAlreadyAnalyzed}
            onChange={(e) => setSkipAlreadyAnalyzed(e.currentTarget.checked)}
            disabled={running}
          />
          <Checkbox
            label="Save best-move variations for mistakes and blunders"
            checked={annotateVariations}
            onChange={(e) => setAnnotateVariations(e.currentTarget.checked)}
            disabled={running}
          />
          <Group gap={6} align="flex-start">
            <IconShieldCheck size={14} style={{ marginTop: 2, flexShrink: 0 }} />
            <Text size="xs" c="dimmed">
              Every completed game is written immediately into the database&apos;s{" "}
              <code>annotations</code> storage (<code>[%eval]</code> + NAGs). Completed reports stay
              saved across app restarts and future Chess.com / Lichess syncs.
            </Text>
          </Group>
        </Stack>

        {/* Running Progress */}
        {running && (
          <Paper withBorder p="xs" radius="md">
            <Stack gap={6}>
              <Group justify="space-between">
                <Text size="xs" fw={600}>
                  Analyzing: {progress.currentLabel}
                </Text>
                <Text size="xs" c="dimmed">
                  Elapsed: {formatDuration(progress.elapsedSec)}
                </Text>
              </Group>
              <Progress value={progressPct} animated size="md" />
              <Group justify="space-between">
                <Text size="xs" c="dimmed">
                  {progress.completed} / {progress.total} saved
                  {progress.skipped > 0 ? ` · ${progress.skipped} skipped` : ""}
                  {progress.failed > 0 ? ` · ${progress.failed} failed` : ""}
                </Text>
                <Text size="xs" fw={600}>
                  {progressPct}%
                </Text>
              </Group>
            </Stack>
          </Paper>
        )}

        {/* Footer Actions */}
        <Group justify="flex-end" mt={4}>
          {running ? (
            <Button
              color="red"
              leftSection={<IconPlayerStop size={16} />}
              onClick={stopAnalysis}
            >
              Cancel (Keep Completed)
            </Button>
          ) : (
            <>
              <Button variant="default" onClick={() => setOpened(false)}>
                Close
              </Button>
              <Button
                leftSection={
                  feasibility.ok ? <IconPlayerPlay size={16} /> : <IconAlertTriangle size={16} />
                }
                disabled={!canStart}
                onClick={startBatchAnalysis}
              >
                {!feasibility.ok
                  ? "Adjust Resources"
                  : gamesToAnalyzeCount > 0
                    ? `Analyze ${gamesToAnalyzeCount.toLocaleString()} Games`
                    : "Start Analysis"}
              </Button>
            </>
          )}
        </Group>
      </Stack>
    </Modal>
  );
}
