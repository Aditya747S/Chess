import {
  Button,
  Checkbox,
  Group,
  Loader,
  Modal,
  NumberInput,
  Progress,
  SegmentedControl,
  Select,
  SimpleGrid,
  Stack,
  Switch,
  Text,
} from "@mantine/core";
import { DateInput } from "@mantine/dates";
import { notifications } from "@mantine/notifications";
import {
  IconAlertTriangle,
  IconClock,
  IconDatabase,
  IconPlayerPlay,
  IconPlayerStop,
} from "@tabler/icons-react";
import dayjs from "dayjs";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { mutate } from "swr";
import { commands, events, type NormalizedGame } from "@/bindings";
import { defaultEngineMatrixAtom, enginesAtom } from "@/state/atoms";
import {
  datasetAnalysisOpenAtom,
  datasetAnalysisQuitRequestAtom,
  datasetAnalysisRunningAtom,
} from "@/state/workbench";
import { parsePGN } from "@/utils/chess";
import {
  buildEngineUciOptions,
  type DatasetBucket,
  type DatasetFilters,
  type DatasetGoMode,
  type DatasetStreamOptions,
  datasetBucketKey,
  datasetBucketsIncludeVariants,
  detectSystemResources,
  estimateDatasetAnalysisTime,
  extractMainlineUcisFromRoot,
  formatDuration,
  formatRam,
  type GameSpeed,
  gameSpeed,
  gameVariantName,
  GAME_SPEED_KEYS,
  GAME_SPEEDS,
  injectAnalysisIntoGamePgn,
  isGameAnalyzed,
  matchesDatasetFilters,
  streamDatasetGames,
  summarizeDatasetBuckets,
  type SystemResources,
  validateAnalysisResources,
} from "@/utils/datasetAnalysis";
import { getDatabases } from "@/utils/db";
import { getDefaultEngine } from "@/utils/defaultEngines";
import { engineSupportsVariants, type LocalEngine } from "@/utils/engines";
import { rulesFromVariant, variantKey } from "@/utils/variants";
import classes from "./DatasetAnalysisModal.module.css";
import { useStackedCard } from "@/hooks/useStackedCard";

interface ScannedDataset {
  file: string;
  title: string;
  buckets: Map<string, DatasetBucket>;
}

function Section({
  title,
  aside,
  children,
}: {
  title: string;
  aside?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className={classes.section}>
      <div className={classes.sectionHead}>
        <h3 className={classes.sectionTitle}>{title}</h3>
        {aside}
      </div>
      {children}
    </section>
  );
}

function Meter({
  label,
  value,
  detail,
  tone,
}: {
  label: string;
  value: number;
  detail: string;
  tone: "ok" | "warn" | "danger";
}) {
  const color = tone === "danger" ? "red" : tone === "warn" ? "orange" : "blue";
  return (
    <div className={classes.meter}>
      <div className={classes.meterHead}>
        <span className={classes.meterLabel}>{label}</span>
        <span className={classes.meterDetail} data-tone={tone}>
          {detail}
        </span>
      </div>
      <Progress value={Math.min(100, value)} color={color} size="xs" />
    </div>
  );
}

export function DatasetAnalysisModal({ onQuitCancel }: { onQuitCancel?: () => void } = {}) {
  const { t } = useTranslation();
  const [opened, setOpened] = useAtom(datasetAnalysisOpenAtom);
  const engines = useAtomValue(enginesAtom);
  const localEngines = useMemo(
    () => (engines ?? []).filter((e): e is LocalEngine => e.type === "local"),
    [engines],
  );
  const defaultEngines = useAtomValue(defaultEngineMatrixAtom);

  const [resources, setResources] = useState<SystemResources>({
    cpuCores:
      typeof navigator !== "undefined" && navigator.hardwareConcurrency
        ? navigator.hardwareConcurrency
        : 4,
    totalRamMb: 8192,
    usableRamMb: 6553,
    source: "browser",
  });
  const [databases, setDatabases] = useState<{ value: string; label: string; gameCount: number }[]>(
    [],
  );
  const [selectedDb, setSelectedDb] = useState<string>("");
  const [scanned, setScanned] = useState<ScannedDataset | null>(null);
  const [scanning, setScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState(0);

  const [engineId, setEngineId] = useState<string>("");
  const [variantEngineId, setVariantEngineId] = useState<string>("");
  const [useDefaultEngines, setUseDefaultEngines] = useState<boolean>(false);
  const [goType, setGoType] = useState<"Time" | "Depth">("Time");
  const [goValue, setGoValue] = useState<number>(300);
  const [coresPerAnalysis, setCoresPerAnalysis] = useState<number>(1);
  const [ramPerAnalysisMb, setRamPerAnalysisMb] = useState<number>(256);
  const [parallelAnalyses, setParallelAnalyses] = useState<number>(2);
  const [skipAlreadyAnalyzed, setSkipAlreadyAnalyzed] = useState<boolean>(true);
  const [annotateVariations, setAnnotateVariations] = useState<boolean>(true);
  const [variantScope, setVariantScope] = useState<DatasetFilters["variants"]>("all");
  const [speedFilters, setSpeedFilters] = useState<GameSpeed[]>([]);
  const [gameScope, setGameScope] = useState<"all" | "lastN" | "dateRange">("all");
  const [lastNGames, setLastNGames] = useState<number>(100);
  const [startDate, setStartDate] = useState<string | undefined>();
  const [endDate, setEndDate] = useState<string | undefined>();
  const streamOptions = useMemo<DatasetStreamOptions>(
    () =>
      gameScope === "lastN"
        ? { lastN: Math.max(1, Math.floor(lastNGames || 1)) }
        : gameScope === "dateRange"
          ? { startDate, endDate }
          : {},
    [gameScope, lastNGames, startDate, endDate],
  );
  const filters = useMemo<DatasetFilters>(
    () => ({ variants: variantScope, speeds: speedFilters }),
    [variantScope, speedFilters],
  );
  const filtered = useMemo(
    () => (scanned ? summarizeDatasetBuckets(scanned.buckets, filters) : null),
    [scanned, filters],
  );

  const [running, setRunning] = useState(false);
  const setRunningAtom = useSetAtom(datasetAnalysisRunningAtom);
  const quitRequest = useAtomValue(datasetAnalysisQuitRequestAtom);
  const handledQuitRequest = useRef(0);

  useEffect(() => {
    setRunningAtom(running);
    return () => setRunningAtom(false);
  }, [running, setRunningAtom]);

  const [minimized, setMinimized] = useState(false);
  const [confirmClose, setConfirmClose] = useState(false);
  const [closeAfterStop, setCloseAfterStop] = useState(false);

  useEffect(() => {
    if (quitRequest <= handledQuitRequest.current) return;
    handledQuitRequest.current = quitRequest;
    if (!running) return;
    setMinimized(false);
    setOpened(true);
    setConfirmClose(true);
  }, [quitRequest, running, setOpened]);
  const stackedBottom = useStackedCard("dataset-analysis", opened && minimized);
  const [activeWork, setActiveWork] = useState(0);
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
  const activeProgressRef = useRef<Map<string, number>>(new Map());
  const timerRef = useRef<number | null>(null);

  const sumActiveProgress = () => {
    let sum = 0;
    for (const value of activeProgressRef.current.values()) sum += value;
    return sum;
  };

  useEffect(() => {
    if (!opened) {
      setMinimized(false);
      return;
    }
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
            label: d.title,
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
    if (localEngines.length === 0) return;
    if (!localEngines.some((e) => e.id === engineId)) {
      setEngineId(localEngines[0].id);
    }
    setVariantEngineId((prev) => {
      if (prev !== engineId && localEngines.some((e) => e.id === prev)) return prev;
      return localEngines.find((e) => e.id !== engineId)?.id ?? localEngines[0].id;
    });
  }, [localEngines, engineId]);

  useEffect(() => {
    if (!opened || !selectedDb) {
      setScanned(null);
      return;
    }
    let cancelled = false;
    setScanning(true);
    setScanProgress(0);
    const dbMeta = databases.find((d) => d.value === selectedDb);
    const expectedTotal = streamOptions.lastN ?? dbMeta?.gameCount ?? 0;

    (async () => {
      try {
        let seen = 0;
        let lastPct = -1;
        const buckets = new Map<string, DatasetBucket>();
        const games = streamDatasetGames(selectedDb, undefined, streamOptions);
        while (true) {
          const next = await games.next();
          if (cancelled) {
            void games.return(undefined);
            return;
          }
          if (next.done) break;
          const game = next.value;
          seen += 1;
          const key = datasetBucketKey(game);
          const bucket = buckets.get(key) ?? { games: 0, analyzed: 0, plies: 0 };
          bucket.games += 1;
          if (isGameAnalyzed(game.moves)) bucket.analyzed += 1;
          bucket.plies += game.ply_count ?? 70;
          buckets.set(key, bucket);
          const pct =
            expectedTotal > 0 ? Math.min(100, Math.floor((seen / expectedTotal) * 100)) : 0;
          if (pct !== lastPct) {
            lastPct = pct;
            setScanProgress(pct);
          }
        }
        if (cancelled) return;
        setScanned({
          file: selectedDb,
          title: dbMeta?.label ?? selectedDb,
          buckets,
        });
      } catch {
        if (!cancelled) setScanned(null);
      } finally {
        if (!cancelled) setScanning(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [opened, selectedDb, databases, streamOptions]);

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
    if (!filtered) return 0;
    return skipAlreadyAnalyzed
      ? Math.max(0, filtered.totalGames - filtered.alreadyAnalyzed)
      : filtered.totalGames;
  }, [filtered, skipAlreadyAnalyzed]);

  const estimate = useMemo(
    () =>
      estimateDatasetAnalysisTime(
        gamesToAnalyzeCount,
        filtered?.avgPlies ?? 70,
        goMode,
        parallelAnalyses,
        coresPerAnalysis,
      ),
    [gamesToAnalyzeCount, filtered?.avgPlies, goMode, parallelAnalyses, coresPerAnalysis],
  );

  const selectedEngine = localEngines.find((e) => e.id === engineId);
  const selectedVariantEngine = localEngines.find((e) => e.id === variantEngineId);
  const splitEngines = variantScope === "all";
  const usingDefaultEngines = useDefaultEngines;
  const primaryEngineLabel = (() => {
    if (splitEngines) {
      return usingDefaultEngines
        ? t("DatasetAnalysis.StandardFallbackEngine")
        : t("DatasetAnalysis.StandardChessEngine");
    }
    const scope =
      variantScope === "variants"
        ? t("DatasetAnalysis.Variant")
        : variantScope === "standard"
          ? t("DatasetAnalysis.Standard")
          : "";
    if (usingDefaultEngines)
      return scope
        ? t("DatasetAnalysis.ScopeFallbackEngine", { scope })
        : t("DatasetAnalysis.FallbackEngine");
    return scope
      ? t("DatasetAnalysis.ScopeEngine", { scope })
      : t("DatasetAnalysis.AnalysisEngine");
  })();
  const enginesConflict = splitEngines && Boolean(engineId) && engineId === variantEngineId;
  const needsVariantEngine = useMemo(
    () => (scanned ? datasetBucketsIncludeVariants(scanned.buckets, filters) : false),
    [scanned, filters],
  );
  // Which engine actually handles variant games in the current mode, if known.
  const variantCapableEngine = usingDefaultEngines
    ? null
    : splitEngines
      ? selectedVariantEngine
      : selectedEngine;
  const engineCannotAnalyzeVariants =
    needsVariantEngine &&
    Boolean(variantCapableEngine) &&
    !engineSupportsVariants(variantCapableEngine);
  const canStart =
    !running &&
    !scanning &&
    Boolean(scanned) &&
    gamesToAnalyzeCount > 0 &&
    Boolean(selectedEngine) &&
    (!splitEngines || Boolean(selectedVariantEngine)) &&
    !enginesConflict &&
    !engineCannotAnalyzeVariants &&
    feasibility.ok;

  const engineForGame = (game: NormalizedGame): LocalEngine | undefined => {
    const variant = variantKey(gameVariantName(game));
    if (usingDefaultEngines) {
      const defaultId = getDefaultEngine(defaultEngines, variant, gameSpeed(game));
      const fromDefaults = localEngines.find((e) => e.id === defaultId);
      if (fromDefaults) return fromDefaults;
    }
    if (splitEngines) {
      return variant === "standard" ? selectedEngine : selectedVariantEngine;
    }
    return selectedEngine;
  };

  const stopAnalysis = () => {
    cancelRef.current = true;
    for (const id of activeJobIdsRef.current) {
      commands.cancelAnalysis(id).catch(() => {});
    }
  };

  // Stop-and-close waits for the workers to release their engines instead of
  // hiding the modal while searches are still winding down.
  useEffect(() => {
    if (!closeAfterStop || running) return;
    setCloseAfterStop(false);
    setMinimized(false);
    setOpened(false);
  }, [closeAfterStop, running, setOpened]);

  useEffect(() => {
    return () => {
      if (timerRef.current) window.clearInterval(timerRef.current);
      // The modal cannot be closed mid-run, but an app teardown must not leave
      // engines searching: cancel every job the batch still owns.
      cancelRef.current = true;
      for (const id of activeJobIdsRef.current) {
        commands.cancelAnalysis(id).catch(() => {});
      }
    };
  }, []);

  useEffect(() => {
    if (!running) return;
    const unlisten = events.progressEvent.listen(({ payload }) => {
      if (!activeJobIdsRef.current.has(payload.id)) return;
      activeProgressRef.current.set(
        payload.id,
        payload.finished ? 1 : Math.min(1, Math.max(0, payload.progress / 100)),
      );
      setActiveWork(sumActiveProgress());
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, [running]);

  const startBatchAnalysis = async () => {
    if (!scanned || !selectedEngine || !feasibility.ok || engineCannotAnalyzeVariants) return;
    if (splitEngines && (!selectedVariantEngine || enginesConflict)) return;

    cancelRef.current = false;
    activeJobIdsRef.current.clear();
    activeProgressRef.current.clear();
    setActiveWork(0);
    const startMs = Date.now();
    setRunning(true);
    setProgress({
      total: filtered?.totalGames ?? 0,
      completed: 0,
      skipped: 0,
      failed: 0,
      currentLabel: t("DatasetAnalysis.StartingWorkers"),
      elapsedSec: 0,
    });

    timerRef.current = window.setInterval(() => {
      setProgress((prev) => ({ ...prev, elapsedSec: Math.floor((Date.now() - startMs) / 1000) }));
    }, 1000);

    const uciOptionsByEngine = new Map<string, ReturnType<typeof buildEngineUciOptions>>();
    const uciOptionsFor = (engine: LocalEngine) => {
      const cached = uciOptionsByEngine.get(engine.id);
      if (cached) return cached;
      const built = buildEngineUciOptions(engine.settings, coresPerAnalysis, ramPerAnalysisMb);
      uciOptionsByEngine.set(engine.id, built);
      return built;
    };

    let completed = 0;
    let skipped = 0;
    let failed = 0;
    const analyzedBuckets = new Map<string, number>();

    const workerCount = Math.max(1, Math.floor(parallelAnalyses));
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

    const games = streamDatasetGames(
      scanned.file,
      (game) => matchesDatasetFilters(game, filters),
      streamOptions,
    );

    const runWorker = async (workerId: number) => {
      while (!cancelRef.current) {
        let next: IteratorResult<NormalizedGame>;
        try {
          next = await games.next();
        } catch {
          // A failed page read ends the batch cleanly instead of rejecting
          // Promise.all while the other workers still have engines running.
          failed += 1;
          break;
        }
        if (next.done || cancelRef.current) break;
        const game = next.value;

        if (skipAlreadyAnalyzed && isGameAnalyzed(game.moves)) {
          skipped += 1;
          setProgress((prev) => ({ ...prev, skipped }));
          continue;
        }

        const engine = engineForGame(game);
        if (!engine) {
          failed += 1;
          setProgress((prev) => ({ ...prev, failed }));
          continue;
        }

        const jobId = `dataset_${workerId}_${game.id}_${Date.now()}`;
        const label = `${game.white || "?"} vs ${game.black || "?"}`;

        setProgress((prev) => ({ ...prev, currentLabel: label }));
        activeJobIdsRef.current.add(jobId);

        try {
          const parsed = await parsePGN(game.moves, game.fen, gameVariantName(game));
          // A stop during parsing was aimed at a job id the backend does not
          // know yet, so it must be re-checked before the search starts.
          if (cancelRef.current) break;
          const ucis = extractMainlineUcisFromRoot(parsed.root);
          if (ucis.length === 0) {
            skipped += 1;
            continue;
          }
          if (cancelRef.current) break;

          const res = await commands.analyzeGame(
            jobId,
            engine.path,
            goMode,
            {
              annotateNovelties: false,
              fen: parsed.root.fen,
              referenceDb: null,
              reversed: true,
              moves: ucis,
            },
            (() => {
              const rules = rulesFromVariant(gameVariantName(game));
              return [
                ...uciOptionsFor(engine).filter((o) => o.name.toLowerCase() !== "uci_variant"),
                ...(rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }]),
              ];
            })(),
          );

          if (cancelRef.current) break;

          if (res.status === "ok" && res.data.length > 0) {
            const updatedPgn = await injectAnalysisIntoGamePgn(game, res.data, {
              showVariations: annotateVariations,
              engineName: engine.name,
            });
            const writeRes = await safeEnqueueWrite(() =>
              commands.writeDbGame(scanned.file, game.id, updatedPgn),
            );
            if (writeRes.status === "ok") {
              completed += 1;
              const key = datasetBucketKey(game);
              analyzedBuckets.set(key, (analyzedBuckets.get(key) ?? 0) + 1);
            } else {
              failed += 1;
            }
          } else {
            failed += 1;
          }
        } catch {
          if (!cancelRef.current) failed += 1;
        } finally {
          activeJobIdsRef.current.delete(jobId);
          activeProgressRef.current.delete(jobId);
          setActiveWork(sumActiveProgress());
          setProgress((prev) => ({ ...prev, completed, failed, skipped }));
        }
      }
    };

    try {
      // allSettled: one worker failing must not abandon the others mid-search.
      await Promise.allSettled(Array.from({ length: workerCount }, (_, i) => runWorker(i + 1)));
    } finally {
      if (timerRef.current) {
        window.clearInterval(timerRef.current);
        timerRef.current = null;
      }
      setRunning(false);
      setActiveWork(0);
      activeProgressRef.current.clear();
      // Revalidate database table & Insights SWR caches so newly saved accuracy shows immediately.
      void mutate(
        (key) =>
          Array.isArray(key) &&
          (key[0] === "games" || key[0] === "database-insights-games") &&
          key[1] === scanned.file,
      );
      setScanned((prev) => {
        if (!prev) return prev;
        const buckets = new Map(prev.buckets);
        for (const [key, count] of analyzedBuckets) {
          const bucket = buckets.get(key) ?? { games: 0, analyzed: 0, plies: 0 };
          buckets.set(key, {
            ...bucket,
            analyzed: Math.min(bucket.games, bucket.analyzed + count),
          });
        }
        return { ...prev, buckets };
      });
      notifications.show({
        title: cancelRef.current
          ? t("DatasetAnalysis.CancelledTitle")
          : t("DatasetAnalysis.CompleteTitle"),
        message:
          failed > 0
            ? t("DatasetAnalysis.SavedGamesFailed", { count: completed, failed })
            : t("DatasetAnalysis.SavedGames", { count: completed }),
        color: cancelRef.current ? "yellow" : "green",
      });
    }
  };

  const processed = progress.completed + progress.failed + progress.skipped;
  const progressPct =
    progress.total > 0
      ? Math.min(100, Math.round(((processed + activeWork) / progress.total) * 100))
      : 0;

  const cpuTone =
    feasibility.totalCoresRequested > resources.cpuCores
      ? "danger"
      : feasibility.cpuUtilizationPct >= 100
        ? "warn"
        : "ok";
  const ramTone =
    feasibility.totalRamRequestedMb > resources.usableRamMb
      ? "danger"
      : feasibility.ramUtilizationPct > 75
        ? "warn"
        : "ok";

  return (
    <>
      <Modal
        opened={opened && !minimized}
        onClose={() => {
          if (running) {
            setConfirmClose(true);
            return;
          }
          setMinimized(false);
          setOpened(false);
        }}
        closeOnClickOutside={!running}
        closeOnEscape={!running}
        title={
          <Group gap={8}>
            <IconDatabase size={17} />
            <Text fw={600} size="sm">
              {t("DatasetAnalysis.Title")}
            </Text>
          </Group>
        }
        size={680}
        centered
        classNames={{ body: classes.body }}
      >
        <div className={classes.content}>
          <Section title={t("DatasetAnalysis.Source")}>
            <Select
              label={t("DatasetAnalysis.Dataset")}
              placeholder={
                databases.length === 0
                  ? t("DatasetAnalysis.NoDatabases")
                  : t("DatasetAnalysis.SelectDatabase")
              }
              data={databases}
              value={selectedDb || null}
              onChange={(v) => setSelectedDb(v ?? "")}
              disabled={running}
              size="xs"
              radius="xs"
            />
            <Switch
              size="xs"
              checked={useDefaultEngines}
              onChange={(e) => setUseDefaultEngines(e.currentTarget.checked)}
              disabled={running}
              label={t("DatasetAnalysis.UseDefaultEngines")}
              description={t("DatasetAnalysis.UseDefaultEnginesDesc")}
            />
            <SimpleGrid cols={{ base: 1, sm: splitEngines ? 2 : 1 }} spacing="sm">
              <Select
                label={primaryEngineLabel}
                placeholder={
                  localEngines.length === 0
                    ? t("DatasetAnalysis.AddEngineFirst")
                    : t("DatasetAnalysis.SelectEngine")
                }
                data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
                value={engineId || null}
                onChange={(v) => setEngineId(v ?? "")}
                disabled={running}
                size="xs"
                radius="xs"
              />
              {splitEngines && (
                <Select
                  label={
                    usingDefaultEngines
                      ? t("DatasetAnalysis.ScopeFallbackEngine", {
                          scope: t("DatasetAnalysis.Variant"),
                        })
                      : t("DatasetAnalysis.ScopeEngine", { scope: t("DatasetAnalysis.Variant") })
                  }
                  placeholder={
                    localEngines.length === 0
                      ? t("DatasetAnalysis.AddEngineFirst")
                      : t("DatasetAnalysis.SelectEngine")
                  }
                  data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
                  value={variantEngineId || null}
                  onChange={(v) => setVariantEngineId(v ?? "")}
                  disabled={running}
                  size="xs"
                  radius="xs"
                />
              )}
            </SimpleGrid>
            <div className={classes.summaryLine}>
              {scanned && filtered ? (
                <>
                  <span>
                    {t("DatasetAnalysis.GamesCount", {
                      count: filtered.totalGames,
                      formattedCount: filtered.totalGames.toLocaleString(),
                    })}
                  </span>
                  <span className={classes.dot} />
                  <span>
                    {t("DatasetAnalysis.AlreadyAnalyzed", {
                      total: filtered.alreadyAnalyzed.toLocaleString(),
                    })}
                  </span>
                  <span className={classes.dot} />
                  <span>
                    {t("DatasetAnalysis.ToAnalyze", {
                      total: gamesToAnalyzeCount.toLocaleString(),
                    })}
                  </span>
                  <span className={classes.dot} />
                  <span>{t("DatasetAnalysis.PliesPerGame", { plies: filtered.avgPlies })}</span>
                </>
              ) : scanning ? (
                <>
                  <Loader size={12} />
                  <span>{t("DatasetAnalysis.Scanning", { percent: scanProgress })}</span>
                </>
              ) : (
                <span>
                  {databases.length === 0
                    ? t("DatasetAnalysis.DesktopOnly")
                    : t("DatasetAnalysis.SelectToScan")}
                </span>
              )}
            </div>
            {enginesConflict && (
              <div className={classes.issue} data-tone="error">
                <IconAlertTriangle size={13} />
                <span>{t("DatasetAnalysis.ChooseTwoEngines")}</span>
              </div>
            )}
            {engineCannotAnalyzeVariants && (
              <div className={classes.issue} data-tone="error">
                <IconAlertTriangle size={13} />
                <span>
                  {splitEngines
                    ? t("DatasetAnalysis.VariantEngineRequiredSplit")
                    : t("DatasetAnalysis.VariantEngineRequired")}
                </span>
              </div>
            )}
          </Section>

          <Section
            title={t("DatasetAnalysis.GamesToInclude")}
            aside={<span className={classes.sectionAside}>{t("DatasetAnalysis.FiltersHint")}</span>}
          >
            <SegmentedControl
              fullWidth
              size="xs"
              value={gameScope}
              onChange={(value) =>
                setGameScope((value as "all" | "lastN" | "dateRange" | null) ?? "all")
              }
              disabled={running}
              data={[
                { value: "all", label: t("DatasetAnalysis.AllGames") },
                { value: "lastN", label: t("DatasetAnalysis.LastNGames") },
                { value: "dateRange", label: t("DatasetAnalysis.DateRange") },
              ]}
            />
            {gameScope === "lastN" && (
              <NumberInput
                label={t("DatasetAnalysis.LastNGamesCount")}
                value={lastNGames}
                onChange={(v) => setLastNGames(Math.max(1, Number(v) || 1))}
                min={1}
                max={Math.max(
                  1,
                  databases.find((d) => d.value === selectedDb)?.gameCount ?? 1000000,
                )}
                w={160}
                size="xs"
                radius="xs"
                disabled={running}
              />
            )}
            {gameScope === "dateRange" && (
              <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
                <DateInput
                  label={t("Common.From")}
                  placeholder="YYYY-MM-DD"
                  clearable
                  valueFormat="YYYY-MM-DD"
                  maxDate={endDate ? dayjs(endDate, "YYYY.MM.DD").toDate() : undefined}
                  value={startDate ? dayjs(startDate, "YYYY.MM.DD").toDate() : null}
                  onChange={(value) =>
                    setStartDate(value ? dayjs(value).format("YYYY.MM.DD") : undefined)
                  }
                  size="xs"
                  radius="xs"
                  disabled={running}
                />
                <DateInput
                  label={t("Common.To")}
                  placeholder="YYYY-MM-DD"
                  clearable
                  valueFormat="YYYY-MM-DD"
                  minDate={startDate ? dayjs(startDate, "YYYY.MM.DD").toDate() : undefined}
                  value={endDate ? dayjs(endDate, "YYYY.MM.DD").toDate() : null}
                  onChange={(value) =>
                    setEndDate(value ? dayjs(value).format("YYYY.MM.DD") : undefined)
                  }
                  size="xs"
                  radius="xs"
                  disabled={running}
                />
              </SimpleGrid>
            )}
            <SegmentedControl
              fullWidth
              size="xs"
              value={variantScope}
              onChange={(value) =>
                setVariantScope((value as DatasetFilters["variants"] | null) ?? "all")
              }
              disabled={running}
              data={[
                { value: "all", label: t("DatasetAnalysis.AllVariants") },
                { value: "standard", label: t("DatasetAnalysis.StandardOnly") },
                { value: "variants", label: t("DatasetAnalysis.VariantsOnly") },
              ]}
            />
            <Checkbox.Group
              value={speedFilters}
              onChange={(value) => setSpeedFilters(value as GameSpeed[])}
            >
              <Group gap="md">
                {GAME_SPEEDS.map((speed) => (
                  <Checkbox
                    key={speed.value}
                    value={speed.value}
                    label={t(GAME_SPEED_KEYS[speed.value])}
                    size="xs"
                    disabled={running}
                  />
                ))}
              </Group>
            </Checkbox.Group>
          </Section>

          <Section title={t("DatasetAnalysis.SearchBudget")}>
            <Group align="flex-end" gap="sm" wrap="nowrap">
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
                  { value: "Time", label: t("DatasetAnalysis.TimePerMove") },
                  { value: "Depth", label: t("DatasetAnalysis.FixedDepth") },
                ]}
                style={{ flex: 1 }}
              />
              <NumberInput
                label={
                  goType === "Depth"
                    ? t("DatasetAnalysis.DepthPlies")
                    : t("DatasetAnalysis.TimePerMoveMs")
                }
                value={goValue}
                onChange={(v) => setGoValue(Number(v) || (goType === "Depth" ? 14 : 300))}
                min={goType === "Depth" ? 1 : 50}
                max={goType === "Depth" ? 40 : 60000}
                step={goType === "Depth" ? 1 : 50}
                w={150}
                size="xs"
                radius="xs"
                disabled={running}
              />
            </Group>
          </Section>

          <Section
            title={t("DatasetAnalysis.Resources")}
            aside={
              <span className={classes.sectionAside}>
                {resources.source === "browser"
                  ? t("DatasetAnalysis.ResourceSummaryEstimated", {
                      cores: resources.cpuCores,
                      ram: formatRam(resources.totalRamMb),
                    })
                  : t("DatasetAnalysis.ResourceSummary", {
                      cores: resources.cpuCores,
                      ram: formatRam(resources.totalRamMb),
                    })}
              </span>
            }
          >
            <SimpleGrid cols={{ base: 1, sm: 3 }} spacing="sm">
              <NumberInput
                label={t("DatasetAnalysis.CoresPerAnalysis")}
                description={t("DatasetAnalysis.UciThreads")}
                value={coresPerAnalysis}
                onChange={(v) => setCoresPerAnalysis(Math.max(1, Number(v) || 1))}
                min={1}
                max={Math.max(1, resources.cpuCores * 2)}
                size="xs"
                radius="xs"
                disabled={running}
              />
              <NumberInput
                label={t("DatasetAnalysis.HashPerAnalysis")}
                description={t("DatasetAnalysis.MbOfRam")}
                value={ramPerAnalysisMb}
                onChange={(v) => setRamPerAnalysisMb(Math.max(16, Number(v) || 16))}
                min={16}
                max={65536}
                step={64}
                size="xs"
                radius="xs"
                disabled={running}
              />
              <NumberInput
                label={t("DatasetAnalysis.ParallelAnalyses")}
                description={t("DatasetAnalysis.ConcurrentEngines")}
                value={parallelAnalyses}
                onChange={(v) => setParallelAnalyses(Math.max(1, Number(v) || 1))}
                min={1}
                max={Math.max(1, resources.cpuCores * 2)}
                size="xs"
                radius="xs"
                disabled={running}
              />
            </SimpleGrid>
            <div className={classes.meters}>
              <Meter
                label={t("DatasetAnalysis.Cpu")}
                value={feasibility.cpuUtilizationPct}
                detail={t("DatasetAnalysis.CpuDetail", {
                  requested: feasibility.totalCoresRequested,
                  available: resources.cpuCores,
                  percent: feasibility.cpuUtilizationPct,
                })}
                tone={cpuTone}
              />
              <Meter
                label={t("DatasetAnalysis.Memory")}
                value={feasibility.ramUtilizationPct}
                detail={t("DatasetAnalysis.MemoryDetail", {
                  requested: formatRam(feasibility.totalRamRequestedMb),
                  usable: formatRam(resources.usableRamMb),
                  percent: feasibility.ramUtilizationPct,
                })}
                tone={ramTone}
              />
            </div>
            {feasibility.errors.map((err) => (
              <div key={err} className={classes.issue} data-tone="error">
                <IconAlertTriangle size={13} />
                <span>{err}</span>
              </div>
            ))}
            {feasibility.ok &&
              feasibility.warnings.map((warn) => (
                <div key={warn} className={classes.issue} data-tone="warn">
                  <IconAlertTriangle size={13} />
                  <span>{warn}</span>
                </div>
              ))}
          </Section>

          <Section title={t("DatasetAnalysis.Output")}>
            <Stack gap={6}>
              <Checkbox
                size="xs"
                label={t("DatasetAnalysis.SkipAnalyzed")}
                checked={skipAlreadyAnalyzed}
                onChange={(e) => setSkipAlreadyAnalyzed(e.currentTarget.checked)}
                disabled={running}
              />
              <Checkbox
                size="xs"
                label={t("DatasetAnalysis.SaveVariations")}
                checked={annotateVariations}
                onChange={(e) => setAnnotateVariations(e.currentTarget.checked)}
                disabled={running}
              />
            </Stack>
            <div className={classes.estimate}>
              <span className={classes.estimateLabel}>
                <IconClock size={14} />
                {t("DatasetAnalysis.EstimatedTime")}
              </span>
              <strong className={classes.estimateValue}>
                {gamesToAnalyzeCount > 0 ? `~${estimate.formatted}` : "—"}
              </strong>
              <span className={classes.estimateMeta}>
                {gamesToAnalyzeCount > 0
                  ? t("DatasetAnalysis.EstimateMeta", {
                      positions: estimate.totalPositions.toLocaleString(),
                      seconds: estimate.perGameSeconds.toFixed(1),
                      count: parallelAnalyses,
                    })
                  : t("DatasetAnalysis.SelectDataset")}
              </span>
            </div>
            <Text size="xs" c="dimmed" lh={1.45}>
              {t("DatasetAnalysis.WriteDirectly")}
            </Text>
          </Section>

          {running && (
            <section className={classes.running}>
              <div className={classes.runningHead}>
                <span className={classes.runningTitle}>{t("DatasetAnalysis.Analyzing")}</span>
                <span className={classes.runningLabel} title={progress.currentLabel}>
                  {progress.currentLabel || t("DatasetAnalysis.Starting")}
                </span>
                <span className={classes.runningElapsed}>
                  {formatDuration(progress.elapsedSec)}
                </span>
              </div>
              <Progress value={progressPct} animated size="sm" />
              <div className={classes.runningMeta}>
                <span>
                  {t(
                    progress.failed > 0 && progress.skipped > 0
                      ? "DatasetAnalysis.ProgressFailedSkipped"
                      : progress.failed > 0
                        ? "DatasetAnalysis.ProgressFailed"
                        : progress.skipped > 0
                          ? "DatasetAnalysis.ProgressSkipped"
                          : "DatasetAnalysis.ProgressSaved",
                    {
                      saved: progress.completed,
                      failed: progress.failed,
                      skipped: progress.skipped,
                    },
                  )}
                </span>
                <span className={classes.runningPct}>{progressPct}%</span>
              </div>
            </section>
          )}

          <div className={classes.footer}>
            <Button variant="default" size="xs" onClick={() => setMinimized(true)}>
              {t("DatasetAnalysis.Minimize")}
            </Button>
            {running ? (
              <Button
                color="red"
                size="xs"
                leftSection={<IconPlayerStop size={14} />}
                onClick={stopAnalysis}
              >
                {t("DatasetAnalysis.CancelKeepCompleted")}
              </Button>
            ) : (
              <>
                <Button variant="default" size="xs" onClick={() => setOpened(false)}>
                  {t("DatasetAnalysis.Close")}
                </Button>
                <Button
                  size="xs"
                  leftSection={
                    feasibility.ok ? <IconPlayerPlay size={14} /> : <IconAlertTriangle size={14} />
                  }
                  disabled={!canStart}
                  onClick={startBatchAnalysis}
                >
                  {!feasibility.ok
                    ? t("DatasetAnalysis.AdjustResources")
                    : gamesToAnalyzeCount > 0
                      ? t("DatasetAnalysis.AnalyzeGames", {
                          count: gamesToAnalyzeCount,
                          formattedCount: gamesToAnalyzeCount.toLocaleString(),
                        })
                      : t("DatasetAnalysis.NothingToAnalyze")}
                </Button>
              </>
            )}
          </div>
        </div>
      </Modal>
      <Modal
        opened={confirmClose}
        onClose={() => {
          setConfirmClose(false);
          onQuitCancel?.();
        }}
        title={t("DatasetAnalysis.ConfirmCloseTitle")}
        centered
        withCloseButton={false}
      >
        <Stack gap="md">
          <span>{t("DatasetAnalysis.ConfirmCloseMessage")}</span>
          <Group justify="flex-end">
            <Button
              variant="default"
              onClick={() => {
                setConfirmClose(false);
                onQuitCancel?.();
              }}
            >
              {t("Common.Cancel")}
            </Button>
            <Button
              color="red"
              onClick={() => {
                setConfirmClose(false);
                setCloseAfterStop(true);
                stopAnalysis();
              }}
            >
              {t("DatasetAnalysis.StopAndClose")}
            </Button>
          </Group>
        </Stack>
      </Modal>
      {opened && minimized && (
        <div
          style={{
            position: "fixed",
            right: 16,
            bottom: stackedBottom,
            zIndex: 500,
            minWidth: 300,
            padding: 8,
            borderRadius: 8,
            border: "1px solid var(--ui-border)",
            background: "var(--ui-surface-subtle)",
            boxShadow: "var(--ui-shadow-modal)",
          }}
        >
          <Group justify="space-between">
            <span>{t("DatasetAnalysis.Analyzing")}</span>
            <Group gap="xs">
              <Button size="xs" variant="light" onClick={() => setMinimized(false)}>
                {t("DatasetAnalysis.Restore")}
              </Button>
              {running && (
                <Button size="xs" color="red" onClick={stopAnalysis}>
                  {t("Common.Stop")}
                </Button>
              )}
            </Group>
          </Group>
          {running && <Progress value={progressPct} size="sm" mt={6} animated />}
        </div>
      )}
    </>
  );
}
