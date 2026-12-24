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
  Progress,
  Radio,
  ScrollArea,
  SegmentedControl,
  Select,
  Stack,
  Text,
} from "@mantine/core";
import { notifications } from "@mantine/notifications";
import {
  IconAlertCircle,
  IconCopy,
  IconPlayerPlay,
  IconPlayerStop,
  IconPlus,
  IconTrash,
} from "@tabler/icons-react";
import { useAtomValue, useSetAtom } from "jotai";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  events,
  type DeepAnalysisNode,
  type DeepAnalysisOptions,
  type ScoreValue,
} from "@/bindings";
import type { Engine } from "@/utils/engines";
import {
  appendEvaluations,
  createProject,
  deleteProject,
  listProjects,
  queryPosition,
  type ProjectSummary,
  type StoredEvaluation,
} from "@/utils/analysisProjects";
import { useProgress } from "@/hooks/useProgress";
import { useStackedCard } from "@/hooks/useStackedCard";
import { variantInfo, rulesFromVariant } from "@/utils/variants";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import { enginesAtom } from "@/state/atoms";
import {
  deepAnalysisLinesAtom,
  deepAnalysisQuitRequestAtom,
  deepAnalysisRunningAtom,
  insertPvRequestAtom,
} from "@/state/workbench";
import { unwrap } from "@/utils/unwrap";
import { formatScore } from "@/utils/score";

type Props = {
  opened: boolean;
  onClose: () => void;
  target: { fen: string; moves: string[]; variant?: string | null } | null;
  /// Called when the quit-triggered cancel confirmation is dismissed.
  onQuitCancel?: () => void;
};

function scoreToCp(value: ScoreValue): number {
  return value.type === "cp" ? value.value : value.value > 0 ? 100000 : -100000;
}

function formatCp(value: number | null): string {
  if (value === null) return "—";
  if (Math.abs(value) >= 100000) return value > 0 ? "#" : "-#";
  return `${value > 0 ? "+" : ""}${(value / 100).toFixed(2)}`;
}

function cacheKey(fen: string, moves: string[], variant?: string | null) {
  return `${variant ?? "standard"}|${fen}|${moves.join(" ")}`;
}

// Streamed and final nodes for the same path are the same row; the final one wins.
function mergeNodes(base: DeepAnalysisNode[], incoming: DeepAnalysisNode[]): DeepAnalysisNode[] {
  const byPath = new Map(base.map((node) => [node.path.join(" "), node]));
  for (const node of incoming) byPath.set(node.path.join(" "), node);
  return [...byPath.values()];
}

const defaults: DeepAnalysisOptions = {
  searchMode: "time",
  totalTimeMinutes: 480,
  timeSeconds: 300,
  depthMoves: 11,
  rootExtraTimeSeconds: 0,
  rootExtraDepthMoves: 0,
  branchFactors: [5, 3, 2, 1],
  branchSide: "both",
  variationLength: 6,
  evalWindowCp: 80,
  cutBadLines: false,
  ignorePaths: [],
  forceExpandPaths: [],
};

export default function DeepAnalysisModal({ opened, onClose, target, onQuitCancel }: Props) {
  const { t } = useTranslation();
  const fen = target?.fen ?? "";
  const moves = useMemo(() => target?.moves ?? [], [target]);
  const variant = target?.variant;
  const engines = useAtomValue(enginesAtom) ?? [];
  const setInsertPvRequest = useSetAtom(insertPvRequestAtom);
  const setDeepAnalysisLines = useSetAtom(deepAnalysisLinesAtom);
  const localEngines = useMemo(() => engines.filter((e) => e.type === "local"), [engines]);
  const [selected, setSelected] = useState<string[]>([]);
  const [options, setOptions] = useState<DeepAnalysisOptions>(defaults);
  const [threads, setThreads] = useState(1);
  const [hashMb, setHashMb] = useState(16);
  const [memoryMb, setMemoryMb] = useState<number | null>(null);
  const [minimized, setMinimized] = useState(false);
  const [confirmClose, setConfirmClose] = useState(false);
  const stackedBottom = useStackedCard("deep-analysis", opened && minimized);
  const requestClose = () => {
    if (running) {
      setConfirmClose(true);
      return;
    }
    setMinimized(false);
    onClose();
  };
  const [cached, setCached] = useState<StoredEvaluation[]>([]);
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [projectId, setProjectId] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [view, setView] = useState<"lines" | "tree">("lines");
  const [ignored, setIgnored] = useState<string[]>([]);
  const [forced, setForced] = useState<string[]>([]);

  const toggle = (list: string[], set: (next: string[]) => void, key: string) =>
    set(list.includes(key) ? list.filter((item) => item !== key) : [...list, key]);

  useEffect(() => {
    setIgnored([]);
    setForced([]);
  }, [fen, variant, moves.join(" ")]);

  const [running, setRunning] = useState(false);
  const setRunningAtom = useSetAtom(deepAnalysisRunningAtom);
  const quitRequest = useAtomValue(deepAnalysisQuitRequestAtom);
  const handledQuitRequest = useRef(0);
  // A stop requested between two engines must survive until the loop notices it:
  // cancelling the next engine's id does nothing because it does not exist yet.
  const stopRequested = useRef(false);
  const openedRef = useRef(opened);
  openedRef.current = opened;
  const selectedRef = useRef(selected);
  selectedRef.current = selected;
  const [closeAfterStop, setCloseAfterStop] = useState(false);

  useEffect(() => {
    setRunningAtom(running);
    return () => setRunningAtom(false);
  }, [running, setRunningAtom]);

  useEffect(() => {
    if (quitRequest <= handledQuitRequest.current) return;
    handledQuitRequest.current = quitRequest;
    if (!running) return;
    setMinimized(false);
    setConfirmClose(true);
  }, [quitRequest, running]);

  const [progress, setProgress] = useState(0);
  const [results, setResults] = useState<
    { engine: string; nodes: DeepAnalysisNode[]; truncated: boolean }[]
  >([]);
  const [error, setError] = useState("");
  const [unsupportedEngines, setUnsupportedEngines] = useState<string[]>([]);
  const [checkingSupport, setCheckingSupport] = useState(false);
  const [runId, setRunId] = useState(() => `deep-analysis-${crypto.randomUUID()}`);
  const runIdRef = useRef(runId);
  runIdRef.current = runId;
  const [activeEngine, setActiveEngine] = useState<{
    id: string;
    name: string;
    index: number;
    total: number;
  } | null>(null);
  const activeProgress = useProgress(activeEngine ? `${runId}-${activeEngine.id}` : "");
  const variantLabel = variantInfo(variant).label;
  const variantNeedsEngine = variantInfo(variant).engine === "variant";
  const cpuCores = navigator.hardwareConcurrency ?? 8;
  // Half the machine's RAM is the usual safe ceiling for an engine's hash table.
  const ramHashMb = memoryMb ? Math.floor(memoryMb / 2) : 4096;
  // Engines in other open tabs are already running; their configured Threads
  // and Hash are reserved, so only the remainder is available to this run.
  const engineSetting = (engine: Engine, name: string) =>
    Number(engine.settings?.find((s) => s.name.toLowerCase() === name.toLowerCase())?.value) || 0;
  const busyEngines = engines.filter((e) => e.loaded && !selected.includes(e.id));
  const reservedThreads = busyEngines.reduce((sum, e) => sum + engineSetting(e, "Threads"), 0);
  const reservedHashMb = busyEngines.reduce((sum, e) => sum + engineSetting(e, "Hash"), 0);
  const maxThreads = Math.max(1, cpuCores - reservedThreads);
  const maxHashMb = Math.max(64, ramHashMb - reservedHashMb);
  const resourceError = threads > maxThreads || hashMb > maxHashMb;

  useEffect(() => {
    void commands
      .memorySize()
      .then(setMemoryMb)
      .catch(() => setMemoryMb(null));
  }, []);

  useEffect(() => {
    void (async () => {
      try {
        let list = await listProjects();
        if (list.length === 0) list = [await createProject("Default")];
        setProjects(list);
        setProjectId((prev) => prev ?? list[0].id);
      } catch (e) {
        setError(String(e));
      }
    })();
  }, []);

  useEffect(() => {
    if (!opened || !target || !projectId) {
      setCached([]);
      return;
    }
    let cancelled = false;
    void queryPosition(projectId, cacheKey(target.fen, target.moves, target.variant))
      .then((rows) => {
        if (!cancelled) setCached(rows);
      })
      .catch(() => {
        if (!cancelled) setCached([]);
      });
    return () => {
      cancelled = true;
    };
  }, [opened, target, projectId]);

  useEffect(() => {
    if (!opened) {
      // Closing must release the engine without hiding the loop still winding down.
      stopRequested.current = true;
      for (const id of selectedRef.current) {
        void commands.cancelAnalysis(`${runIdRef.current}-${id}`).catch(() => {});
      }
      setProgress(0);
      setMinimized(false);
      // Results belong to the position they were run on, not to the next open.
      setResults([]);
      setError("");
      return;
    }
    if (localEngines.length > 0) {
      setSelected((prev) =>
        prev.some((id) => localEngines.some((e) => e.id === id))
          ? prev
          : [localEngines.find((e) => e.loaded)?.id ?? localEngines[0].id],
      );
    }
  }, [opened, localEngines]);

  const update = <K extends keyof DeepAnalysisOptions>(key: K, value: DeepAnalysisOptions[K]) =>
    setOptions((old) => ({ ...old, [key]: value }));

  // Mirrors deep_node_budget in src-tauri/src/chess.rs so the badge matches the run.
  const estimatedPositions = useMemo(() => {
    let frontier = 1;
    let total = 1;
    for (let ply = 0; ply < Math.min(options.variationLength, 12); ply++) {
      frontier *= Math.min(10, Math.max(1, options.branchFactors[Math.min(ply, 3)] ?? 1));
      total += frontier;
      if (total >= 2000) return 2000;
    }
    return Math.max(1, total);
  }, [options.branchFactors, options.variationLength]);

  // Ask each selected engine's own UCI_Variant list, so custom engines work too.
  useEffect(() => {
    if (!opened || !variantNeedsEngine || selected.length === 0) {
      setUnsupportedEngines([]);
      setCheckingSupport(false);
      return;
    }
    let cancelled = false;
    setCheckingSupport(true);
    const chosen = localEngines.filter((engine) => selected.includes(engine.id));
    void Promise.all(
      chosen.map(async (engine) =>
        (await engineCanPlayVariant(engine, variant ?? "standard")) ? null : engine.name,
      ),
    ).then((names) => {
      if (cancelled) return;
      setUnsupportedEngines(names.filter((name): name is string => name !== null));
      setCheckingSupport(false);
    });
    return () => {
      cancelled = true;
    };
  }, [opened, selected, variant, variantNeedsEngine, localEngines]);

  // Backpropagate engine scores up the tree (minimax) so a parent line shows
  // the value of its whole subtree, and order siblings by it.
  const treeRows = useMemo(() => {
    return results.map((result) => {
      const own = new Map<string, number>();
      const ply = new Map<string, number>();
      const children = new Map<string, string[]>();
      for (const node of result.nodes) {
        const key = node.path.join(" ");
        ply.set(key, node.ply);
        if (node.best[0]) own.set(key, scoreToCp(node.best[0].score.value));
        if (!node.path.length) continue;
        const parent = node.path.slice(0, -1).join(" ");
        children.set(parent, [...(children.get(parent) ?? []), key]);
      }
      const lines = new Map<string, number>();
      const lineValue = (key: string): number | null => {
        const known = lines.get(key);
        if (known !== undefined) return known;
        const values = (children.get(key) ?? [])
          .map(lineValue)
          .filter((value): value is number => value !== null);
        const value =
          values.length === 0
            ? (own.get(key) ?? null)
            : (ply.get(key) ?? 0) % 2 === 0
              ? Math.max(...values)
              : Math.min(...values);
        if (value !== null) lines.set(key, value);
        return value;
      };
      const rows: { key: string; depth: number; move: string; engine: string; line: string }[] = [];
      const walk = (key: string) => {
        rows.push({
          key,
          depth: key ? key.split(" ").length : 0,
          move: key.split(" ").pop() || t("DeepAnalysis.Root"),
          engine: formatCp(own.get(key) ?? null),
          line: formatCp(lineValue(key)),
        });
        (children.get(key) ?? [])
          .slice()
          .sort((a, b) => (lineValue(b) ?? -1e9) - (lineValue(a) ?? -1e9))
          .forEach(walk);
      };
      walk("");
      return [result.engine, rows] as const;
    });
  }, [results, t]);

  // Steering applies live: the Rust queue reads these sets between nodes.
  useEffect(() => {
    if (!running) return;
    void commands.setDeepSteering(runId, ignored, forced).catch(() => {});
  }, [running, runId, ignored, forced]);

  // Keep the notation-panel mirror live while nodes stream in.
  useEffect(() => {
    if (!running || results.length === 0) return;
    setDeepAnalysisLines(
      results.map((result) => ({
        engine: result.engine,
        lines: result.nodes.slice(0, 12).flatMap((node) =>
          node.best.slice(0, 3).map((line) => ({
            text: `${node.path.length ? `${node.path.join(" ")} · ` : ""}${formatScore(line.score.value)} d${line.depth} ${line.sanMoves.join(" ")}`,
            moves: [...node.path, ...line.sanMoves],
          })),
        ),
      })),
    );
  }, [results, running, setDeepAnalysisLines]);

  // Nodes stream in per engine while the command is still running; the final
  // return value merges over them by path.
  useEffect(() => {
    if (!running) return;
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
    const prefix = `${runId}-`;
    const unlisten = events.deepAnalysisNodeEvent.listen(({ payload }) => {
      if (!payload.id.startsWith(prefix)) return;
      const engineId = payload.id.slice(prefix.length);
      const name = localEngines.find((engine) => engine.id === engineId)?.name ?? engineId;
      setResults((prev) => {
        const index = prev.findIndex((result) => result.engine === name);
        if (index < 0) {
          return [...prev, { engine: name, nodes: [payload.node], truncated: false }];
        }
        const entry = prev[index];
        const key = payload.node.path.join(" ");
        if (entry.nodes.some((node) => node.path.join(" ") === key)) return prev;
        const next = [...prev];
        next[index] = { ...entry, nodes: [...entry.nodes, payload.node] };
        return next;
      });
    });
    return () => {
      void unlisten.then((f) => f()).catch(() => {});
    };
  }, [running, runId, localEngines]);

  const run = async () => {
    if (running) return;
    const chosen = localEngines.filter((e) => selected.includes(e.id));
    if (!chosen.length) return;
    const id = `deep-analysis-${crypto.randomUUID()}`;
    stopRequested.current = false;
    setRunId(id);
    setRunning(true);
    setError("");
    setResults([]);
    setDeepAnalysisLines([]);
    setProgress(0);
    try {
      // Dry run: confirm every selected engine can actually run deep analysis for this variant.
      for (const engine of chosen) {
        if (stopRequested.current || !openedRef.current) return;
        const uciOptions = (engine.settings ?? [])
          .filter((setting) => setting.value != null)
          .map(({ name, value }) => ({ name, value: String(value) }));
        for (const [name, value] of [["Threads", threads], ["Hash", hashMb]] as const) {
          const index = uciOptions.findIndex((o) => o.name.toLowerCase() === name.toLowerCase());
          const option = { name, value: String(value) };
          if (index >= 0) uciOptions[index] = option;
          else uciOptions.push(option);
        }
        const rules = rulesFromVariant(variant);
        const existing = uciOptions.findIndex((o) => o.name.toLowerCase() === "uci_variant");
        const variantOption = { name: "UCI_Variant", value: rules };
        if (existing >= 0) uciOptions[existing] = variantOption;
        else if (rules !== "chess") uciOptions.push(variantOption);
        try {
          unwrap(
            await commands.deepAnalyze(
              `${id}-dry-${engine.id}`,
              engine.path,
              fen,
              moves,
              {
                ...options,
                searchMode: "depth",
                depthMoves: 1,
                totalTimeMinutes: 1,
                timeSeconds: 1,
                rootExtraTimeSeconds: 0,
                rootExtraDepthMoves: 0,
                variationLength: 1,
                branchFactors: [1, 1, 1, 1],
                ignorePaths: [],
                forceExpandPaths: [],
              },
              uciOptions,
            ),
          );
        } catch (e) {
          throw new Error(`${engine.name}: ${String(e)}`);
        }
      }
      const all: { engine: string; nodes: DeepAnalysisNode[]; truncated: boolean }[] = [];
      for (let i = 0; i < chosen.length; i++) {
        if (stopRequested.current || !openedRef.current) break;
        const engine = chosen[i];
        setActiveEngine({ id: engine.id, name: engine.name, index: i + 1, total: chosen.length });
        const uciOptions = (engine.settings ?? [])
          .filter((setting) => setting.value != null)
          .map(({ name, value }) => ({ name, value: String(value) }));
        for (const [name, value] of [
          ["Threads", threads],
          ["Hash", hashMb],
        ] as const) {
          const index = uciOptions.findIndex((o) => o.name.toLowerCase() === name.toLowerCase());
          const option = { name, value: String(value) };
          if (index >= 0) uciOptions[index] = option;
          else uciOptions.push(option);
        }
        const rules = rulesFromVariant(variant);
        const existing = uciOptions.findIndex((o) => o.name.toLowerCase() === "uci_variant");
        const variantOption = { name: "UCI_Variant", value: rules };
        if (existing >= 0) uciOptions[existing] = variantOption;
        else if (rules !== "chess") uciOptions.push(variantOption);
        const response = unwrap(
          await commands.deepAnalyze(
            `${id}-${engine.id}`,
            engine.path,
            fen,
            moves,
            { ...options, ignorePaths: ignored, forceExpandPaths: forced },
            uciOptions,
          ),
        );
        all.push({ engine: engine.name, ...response });
        setResults((prev) => {
          const index = prev.findIndex((result) => result.engine === engine.name);
          const entry = {
            engine: engine.name,
            nodes: mergeNodes(index < 0 ? [] : prev[index].nodes, response.nodes),
            truncated: response.truncated,
          };
          if (index < 0) return [...prev, entry];
          const next = [...prev];
          next[index] = entry;
          return next;
        });
        // Mirror the continuation into the notation panel instead of hiding it in the popup.
        setDeepAnalysisLines(
          all.map((result) => ({
            engine: result.engine,
            lines: result.nodes.slice(0, 12).flatMap((node) =>
              node.best.slice(0, 3).map((line) => ({
                text: `${node.path.length ? `${node.path.join(" ")} · ` : ""}${formatScore(line.score.value)} d${line.depth} ${line.sanMoves.join(" ")}`,
                moves: [...node.path, ...line.sanMoves],
              })),
            ),
          })),
        );
        setProgress(Math.round(((i + 1) / chosen.length) * 100));
      }
      // A stopped run keeps its partial results, but must not store them as final.
      if (stopRequested.current || !openedRef.current) return;

      // Auto-insert analyzed lines into notation (all engines, with evaluations).
      const linesToInsert = all.flatMap((result) =>
        result.nodes.flatMap((node) =>
          node.best.slice(0, 1).map((line) => ({
            moves: [...node.path, ...line.sanMoves],
            score: line.score,
            comment: `${result.engine} · d${line.depth}`,
          })),
        ),
      );
      if (linesToInsert.length > 0) {
        setInsertPvRequest({ id: Date.now(), lines: linesToInsert });
      }
      if (projectId) {
        const key = cacheKey(fen, moves, variant);
        const updated = await appendEvaluations(
          projectId,
          all.flatMap((result) =>
            result.nodes.flatMap((node) =>
              node.best.map((line) => ({
                positionKey: key,
                fen,
                path: node.path,
                ply: node.ply,
                engine: result.engine,
                sanMoves: line.sanMoves,
                score: scoreToCp(line.score.value),
                depth: line.depth,
                createdAt: Date.now(),
                scoreType: line.score.value.type,
                mate: line.score.value.type === "mate" ? line.score.value.value : null,
                wdl: line.score.wdl
                  ? line.score.wdl.map((value) => Math.max(0, Math.round(value)))
                  : null,
                uciMoves: line.uciMoves,
                nodes: line.nodes,
                nps: line.nps,
                seldepth: null,
                multipv: line.multipv,
              })),
            ),
          ),
        );
        if (updated) {
          setProjects((prev) =>
            prev.map((project) => (project.id === updated.id ? updated : project)),
          );
        }
      }
    } catch (e) {
      const message = String(e);
      if (!message.includes("Analysis cancelled")) setError(message);
    } finally {
      setActiveEngine(null);
      setRunning(false);
      if (stopRequested.current || !openedRef.current) {
        // A stopped run is not a finished one: do not leave its progress or
        // notation mirror behind for the next open.
        setProgress(0);
        setDeepAnalysisLines([]);
      }
      if (!openedRef.current) setResults([]);
    }
  };

  const stop = async () => {
    stopRequested.current = true;
    await Promise.allSettled(
      selectedRef.current.map((id) => commands.cancelAnalysis(`${runIdRef.current}-${id}`)),
    );
  };

  useEffect(() => {
    if (!closeAfterStop || running) return;
    setCloseAfterStop(false);
    setMinimized(false);
    onClose();
  }, [closeAfterStop, running, onClose]);

  const removeProject = async () => {
    if (!projectId) return;
    try {
      await deleteProject(projectId);
      const remaining = projects.filter((project) => project.id !== projectId);
      if (remaining.length > 0) {
        setProjects(remaining);
        setProjectId(remaining[0].id);
      } else {
        const project = await createProject("Default");
        setProjects([project]);
        setProjectId(project.id);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setConfirmDelete(false);
    }
  };

  const copyResults = async (source = results) => {
    const text = source
      .map((r) => {
        const header = `=== ${r.engine}${
          r.truncated ? ` (${t("DeepAnalysis.NodeLimitReached")})` : ""
        } ===`;
        const lines = r.nodes.map((node) => {
          const prefix = node.path.length ? node.path.join(" ") : t("DeepAnalysis.Root");
          const score = node.best[0] ? formatScore(node.best[0].score.value) : "—";
          const depth = node.best[0]?.depth ?? 0;
          const pvs = node.best
            .slice(0, 3)
            .map((l) => `  ${l.multipv}. ${l.sanMoves.join(" ")}`)
            .join("\n");
          return `${prefix} · ${score} · d${depth}\n${pvs}`;
        });
        return [header, ...lines].join("\n");
      })
      .join("\n\n");
    await navigator.clipboard.writeText(text);
    notifications.show({
      title: t("Common.Copied"),
      message: t("DeepAnalysis.CopiedToClipboard"),
      color: "teal",
    });
  };

  const activeProject = projects.find((project) => project.id === projectId) ?? null;

  return (
    <>
      <Modal
        opened={opened && !minimized}
        onClose={requestClose}
        title={
          <Group gap="xs">
            <Text fw={700}>{t("DeepAnalysis.Title")}</Text>
            {variantInfo(variant).key !== "standard" && (
              <Badge size="xs" variant="light" color="blue">
                {variantLabel}
              </Badge>
            )}
            <Badge size="xs" variant="light">
              {t("DeepAnalysis.MaxTreeNodes", { count: estimatedPositions })}
            </Badge>
          </Group>
        }
        size="min(900px, 94vw)"
        centered
      >
        <Stack gap="sm">
          <Radio.Group
            label={t("DeepAnalysis.SearchLimit")}
            value={options.searchMode}
            onChange={(v) => update("searchMode", v)}
          >
            <Group mt={6}>
              <Radio value="totalTime" label={t("DeepAnalysis.TotalTime")} />
              <Radio value="time" label={t("DeepAnalysis.TimePerPosition")} />
              <Radio value="depth" label={t("DeepAnalysis.Depth")} />
            </Group>
          </Radio.Group>
          <Group grow align="end">
            {options.searchMode === "totalTime" ? (
              <NumberInput
                label={t("DeepAnalysis.TotalMinutes")}
                min={1}
                max={10080}
                value={options.totalTimeMinutes}
                onChange={(v) => update("totalTimeMinutes", Number(v) || 1)}
              />
            ) : options.searchMode === "time" ? (
              <NumberInput
                label={t("DeepAnalysis.SecondsPerPosition")}
                min={1}
                max={3600}
                value={options.timeSeconds}
                onChange={(v) => update("timeSeconds", Number(v) || 1)}
              />
            ) : (
              <NumberInput
                label={t("DeepAnalysis.DepthMoves")}
                min={1}
                max={100}
                value={options.depthMoves}
                onChange={(v) => update("depthMoves", Number(v) || 1)}
              />
            )}
            {options.searchMode === "time" && (
              <NumberInput
                label={t("DeepAnalysis.ExtraRootSeconds")}
                min={0}
                max={3600}
                value={options.rootExtraTimeSeconds}
                onChange={(v) => update("rootExtraTimeSeconds", Number(v) || 0)}
              />
            )}
            {options.searchMode === "depth" && (
              <NumberInput
                label={t("DeepAnalysis.ExtraRootDepth")}
                min={0}
                max={100}
                value={options.rootExtraDepthMoves}
                onChange={(v) => update("rootExtraDepthMoves", Number(v) || 0)}
              />
            )}
          </Group>
          <Group grow>
            {options.branchFactors.map((factor, i) => (
              <NumberInput
                key={i}
                label={t("DeepAnalysis.BranchingAtPly", { ply: i + 1 })}
                min={1}
                max={10}
                value={factor}
                onChange={(v) =>
                  update(
                    "branchFactors",
                    options.branchFactors.map((n, j) => (j === i ? Number(v) || 1 : n)),
                  )
                }
              />
            ))}
          </Group>
          <Group grow>
            <Select
              label={t("DeepAnalysis.BranchSide")}
              data={[
                { value: "white", label: t("Fen.White") },
                { value: "black", label: t("Fen.Black") },
                { value: "both", label: t("DeepAnalysis.Both") },
              ]}
              value={options.branchSide}
              onChange={(v) => update("branchSide", v ?? "both")}
            />
            <NumberInput
              label={t("DeepAnalysis.VariationLength")}
              min={1}
              max={12}
              value={options.variationLength}
              onChange={(v) => update("variationLength", Number(v) || 1)}
            />
            <NumberInput
              label={t("DeepAnalysis.EvaluationWindow")}
              min={0}
              max={5000}
              value={options.evalWindowCp}
              onChange={(v) => update("evalWindowCp", Number(v) || 0)}
            />
          </Group>
          <Group gap="lg">
            <Checkbox
              label={t("DeepAnalysis.CutLines")}
              checked={options.cutBadLines}
              onChange={(e) => update("cutBadLines", e.currentTarget.checked)}
            />
          </Group>
          <MultiSelect
            label={t("DeepAnalysis.Engines")}
            placeholder={t("DeepAnalysis.SelectEngines")}
            description={t("DeepAnalysis.MultipleEngines")}
            data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
            value={selected}
            onChange={setSelected}
            disabled={running}
          />
          {localEngines.length === 0 && (
            <Alert color="blue" variant="light" icon={<IconAlertCircle size={16} />}>
              {t("DeepAnalysis.NoLocalEngines")}
            </Alert>
          )}
          <Group grow align="end">
            <NumberInput
              label={t("DeepAnalysis.Threads")}
              description={t("DeepAnalysis.ThreadsDetected", {
                count: maxThreads,
                total: cpuCores,
              })}
              min={1}
              max={maxThreads}
              value={threads}
              onChange={(v) => setThreads(Number(v) || 1)}
              disabled={running}
            />
            <NumberInput
              label={t("DeepAnalysis.Hash")}
              description={
                memoryMb
                  ? t("DeepAnalysis.HashDetected", { max: maxHashMb, memory: memoryMb })
                  : undefined
              }
              min={1}
              max={maxHashMb}
              value={hashMb}
              onChange={(v) => setHashMb(Number(v) || 1)}
              disabled={running}
            />
          </Group>
          {resourceError && (
            <Alert color="red" variant="light" icon={<IconAlertCircle size={16} />}>
              {t("DeepAnalysis.ResourceLimit", { cores: maxThreads, hash: maxHashMb })}
            </Alert>
          )}
          {variantNeedsEngine && selected.length > 0 && checkingSupport && (
            <Text size="xs" c="dimmed">
              {t("DeepAnalysis.CheckingSupport", { variant: variantLabel })}
            </Text>
          )}
          {variantNeedsEngine && unsupportedEngines.length > 0 && (
            <Alert color="red" variant="light" icon={<IconAlertCircle size={16} />}>
              {t("DeepAnalysis.UnsupportedEngines", {
                engines: unsupportedEngines.join(", "),
                variant: variantLabel,
              })}
            </Alert>
          )}
          {running && (
            <>
              <Progress value={activeEngine ? activeProgress.progress : progress} animated />
              {activeEngine && (
                <Text size="xs" c="dimmed">
                  {t("DeepAnalysis.EngineProgress", {
                    index: activeEngine.index,
                    total: activeEngine.total,
                    engine: activeEngine.name,
                    percent: Math.round(activeProgress.progress),
                  })}
                </Text>
              )}
            </>
          )}
          {error && (
            <Alert color="red" variant="light" icon={<IconAlertCircle size={16} />}>
              {error}
            </Alert>
          )}
          <Group justify="space-between" align="end" gap="xs" wrap="nowrap">
            <Select
              size="xs"
              label={t("DeepAnalysis.Project")}
              style={{ flex: 1, minWidth: 0 }}
              data={projects.map((project) => ({
                value: project.id,
                label: `${project.name} · ${t("DeepAnalysis.Evaluations", {
                  count: project.evaluations,
                })}`,
              }))}
              value={projectId}
              onChange={setProjectId}
              allowDeselect={false}
            />
            <Group gap={4} wrap="nowrap">
              <Button
                size="compact-xs"
                variant="subtle"
                leftSection={<IconPlus size={14} />}
                onClick={() =>
                  void createProject(`Project ${projects.length + 1}`).then((project) => {
                    setProjects((prev) => [project, ...prev]);
                    setProjectId(project.id);
                  })
                }
              >
                {t("DeepAnalysis.NewProject")}
              </Button>
              <Button
                size="compact-xs"
                variant="subtle"
                color="red"
                leftSection={<IconTrash size={14} />}
                disabled={!projectId || running}
                onClick={() => setConfirmDelete(true)}
              >
                {t("Common.Delete")}
              </Button>
            </Group>
          </Group>
          {results.length === 0 && (
            <Paper withBorder p="xs" radius="md">
              <Group justify="space-between" mb={cached.length > 0 ? 6 : 2}>
                <Text size="sm" fw={600}>
                  {t("DeepAnalysis.PreviousRuns")}
                </Text>
                {cached.length > 0 && (
                  <Badge size="xs" variant="light">
                    {cached.length}
                  </Badge>
                )}
              </Group>
              {cached.length === 0 ? (
                <Text size="xs" c="dimmed">
                  {t("DeepAnalysis.NoStoredAnalysis")}
                </Text>
              ) : (
                <ScrollArea.Autosize
                  mah={200}
                  type="auto"
                  scrollbars="y"
                  viewportProps={{
                    tabIndex: 0,
                    "aria-label": t("DeepAnalysis.PreviousRuns"),
                  }}
                >
                  <Stack gap={2} pr="xs">
                    {cached.slice(0, 50).map((evaluation, index) => {
                      const line = evaluation.sanMoves.join(" ");
                      return (
                        <Group
                          key={`${evaluation.engine}-${evaluation.path.join(" ")}-${index}`}
                          gap="xs"
                          wrap="nowrap"
                          align="center"
                        >
                          <Text
                            size="xs"
                            fw={600}
                            style={{
                              maxWidth: 110,
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                          >
                            {evaluation.engine}
                          </Text>
                          <Badge size="xs" variant="light" color="gray">
                            d{evaluation.depth}
                          </Badge>
                          <Text size="xs" fw={600} ff="monospace" style={{ minWidth: 52 }}>
                            {formatCp(evaluation.score)}
                          </Text>
                          <Text
                            size="xs"
                            c="dimmed"
                            ff="monospace"
                            title={line}
                            style={{
                              flex: 1,
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                          >
                            {line}
                          </Text>
                          <Button
                            size="compact-xs"
                            variant="subtle"
                            aria-label={`${t("DeepAnalysis.InsertLine")}: ${line}`}
                            onClick={() =>
                              setInsertPvRequest({
                                id: Date.now(),
                                lines: [
                                  {
                                    moves: [...evaluation.path, ...evaluation.sanMoves],
                                    score: {
                                      value:
                                        evaluation.scoreType === "mate"
                                          ? { type: "mate", value: evaluation.mate ?? 0 }
                                          : { type: "cp", value: evaluation.score },
                                      wdl: (evaluation.wdl as [number, number, number] | null) ?? null,
                                    } as import("@/bindings").Score,
                                    comment: `${evaluation.engine} · d${evaluation.depth}`,
                                  },
                                ],
                              })
                            }
                          >
                            {t("DeepAnalysis.InsertLine")}
                          </Button>
                        </Group>
                      );
                    })}
                  </Stack>
                </ScrollArea.Autosize>
              )}
            </Paper>
          )}
          {results.length > 0 && (
            <Paper withBorder p="xs" radius="md">
              <Group justify="space-between" mb={6}>
                <SegmentedControl
                  size="xs"
                  value={view}
                  onChange={(value) => setView(value as "lines" | "tree")}
                  data={[
                    { value: "lines", label: t("DeepAnalysis.Lines") },
                    { value: "tree", label: t("DeepAnalysis.TreeView") },
                  ]}
                />
              </Group>
              {view === "tree" ? (
                <ScrollArea h={240} type="auto">
                  {treeRows.map(([engine, rows]) => (
                    <div key={engine}>
                      <Text fw={700} size="sm">
                        {engine}
                      </Text>
                      {rows.slice(0, 200).map((row) => (
                        <Group
                          key={`${engine}-${row.key}`}
                          gap={6}
                          wrap="nowrap"
                          style={{ paddingLeft: row.depth * 12 }}
                        >
                          <Text size="xs" ff="monospace" style={{ minWidth: 90 }}>
                            {row.move}
                          </Text>
                          <Text size="xs" c="dimmed">
                            {t("DeepAnalysis.EngineScore")} {row.engine}
                          </Text>
                          <Text size="xs">
                            {t("DeepAnalysis.LineScore")} {row.line}
                          </Text>
                          {row.depth > 0 && (
                            <>
                              <Button
                                size="compact-xs"
                                variant={ignored.includes(row.key) ? "filled" : "subtle"}
                                color={ignored.includes(row.key) ? "red" : "gray"}
                                onClick={() => toggle(ignored, setIgnored, row.key)}
                              >
                                {t("DeepAnalysis.Ignore")}
                              </Button>
                              <Button
                                size="compact-xs"
                                variant={forced.includes(row.key) ? "filled" : "subtle"}
                                color={forced.includes(row.key) ? "teal" : "gray"}
                                onClick={() => toggle(forced, setForced, row.key)}
                              >
                                {t("DeepAnalysis.Force")}
                              </Button>
                            </>
                          )}
                        </Group>
                      ))}
                    </div>
                  ))}
                </ScrollArea>
              ) : (
                <ScrollArea h={240} type="auto">
                  <Stack gap="xs">
                    {results.flatMap((result) => [
                      <Group key={`${result.engine}-head`} justify="space-between">
                        <Text fw={700} size="sm">
                          {result.engine}
                        </Text>
                        <Badge
                          size="xs"
                          color={result.truncated ? "orange" : "teal"}
                          variant="light"
                        >
                          {t("DeepAnalysis.Nodes", { count: result.nodes.length })}
                          {result.truncated ? ` · ${t("DeepAnalysis.LimitReached")}` : ""}
                        </Badge>
                      </Group>,
                      ...result.nodes.map((node, ni) => (
                        <div key={`${result.engine}-${ni}`}>
                          <Text size="sm" fw={600}>
                            {node.path.length
                              ? `${node.path.join(" ")} · `
                              : `${t("DeepAnalysis.Root")} · `}
                            {node.best[0] ? formatScore(node.best[0].score.value) : "—"} ·{" "}
                            {t("DeepAnalysis.Depth")} {node.best[0]?.depth ?? 0}
                            {node.cutLines > 0
                              ? ` · ${t("DeepAnalysis.CutCount", { count: node.cutLines })}`
                              : ""}
                          </Text>
                          {node.best.slice(0, 3).map((line) => (
                            <Group key={line.multipv} gap={6} wrap="nowrap">
                              <Text size="xs" c="dimmed" ff="monospace" style={{ flex: 1 }}>
                                {line.multipv}. {line.sanMoves.join(" ")}
                              </Text>
                              <Button
                                size="compact-xs"
                                variant="subtle"
                                onClick={() =>
                                  setInsertPvRequest({
                                    id: Date.now(),
                                    lines: [
                                      {
                                        moves: [...node.path, ...line.sanMoves],
                                        score: line.score,
                                        comment: `${result.engine} · d${line.depth}`,
                                      },
                                    ],
                                  })
                                }
                              >
                                {t("DeepAnalysis.InsertLine")}
                              </Button>
                            </Group>
                          ))}
                        </div>
                      )),
                    ])}
                  </Stack>
                </ScrollArea>
              )}
            </Paper>
          )}
          <Group justify="space-between">
            <Button variant="default" onClick={requestClose}>
              {t("DeepAnalysis.Close")}
            </Button>
            <Group gap="xs">
              {results.length > 0 && !running && (
                <Button
                  variant="light"
                  leftSection={<IconCopy size={14} />}
                  onClick={() => void copyResults()}
                >
                  {t("DeepAnalysis.CopyTree")}
                </Button>
              )}
              <Button variant="default" onClick={() => setMinimized(true)}>
                {t("DeepAnalysis.Minimize")}
              </Button>
              {running ? (
                <Button
                  color="red"
                  leftSection={<IconPlayerStop size={14} />}
                  onClick={() => void stop()}
                >
                  {t("Common.Stop")}
                </Button>
              ) : (
                <Button
                  leftSection={<IconPlayerPlay size={14} />}
                  onClick={() => void run()}
                  disabled={
                    !selected.length ||
                    checkingSupport ||
                    unsupportedEngines.length > 0 ||
                    resourceError
                  }
                >
                  {t("DeepAnalysis.StartAnalysis")}
                </Button>
              )}
            </Group>
          </Group>
        </Stack>
      </Modal>
      <Modal
        opened={confirmClose}
        onClose={() => {
          setConfirmClose(false);
          onQuitCancel?.();
        }}
        title={t("DeepAnalysis.ConfirmCloseTitle")}
        centered
        withCloseButton={false}
      >
        <Stack gap="md">
          <Text>{t("DeepAnalysis.ConfirmCloseMessage")}</Text>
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
                void stop();
              }}
            >
              {t("DeepAnalysis.StopAndClose")}
            </Button>
          </Group>
        </Stack>
      </Modal>
      <Modal
        opened={confirmDelete}
        onClose={() => setConfirmDelete(false)}
        title={t("DeepAnalysis.DeleteProjectTitle")}
        centered
      >
        <Stack gap="md">
          <Text>
            {t("DeepAnalysis.DeleteProjectMessage", {
              name: activeProject?.name ?? "",
              count: activeProject?.evaluations ?? 0,
            })}
          </Text>
          <Group justify="flex-end">
            <Button variant="default" onClick={() => setConfirmDelete(false)}>
              {t("Common.Cancel")}
            </Button>
            <Button color="red" onClick={() => void removeProject()}>
              {t("Common.Delete")}
            </Button>
          </Group>
        </Stack>
      </Modal>
      {opened && minimized && (
        <Paper
          withBorder
          shadow="md"
          p="xs"
          style={{
            position: "fixed",
            right: 16,
            bottom: stackedBottom,
            zIndex: 500,
            minWidth: 300,
          }}
        >
          <Group justify="space-between">
            <Text size="sm" fw={600}>
              {t("DeepAnalysis.Title")}
              {running ? "…" : ""}
            </Text>
            <Group gap="xs">
              <Button size="xs" variant="light" onClick={() => setMinimized(false)}>
                {t("DeepAnalysis.Restore")}
              </Button>
              {running && (
                <Button size="xs" color="red" onClick={() => void stop()}>
                  {t("Common.Stop")}
                </Button>
              )}
            </Group>
          </Group>
          {running && (
            <Progress
              value={activeEngine ? activeProgress.progress : progress}
              size="sm"
              mt={6}
              animated
            />
          )}
        </Paper>
      )}
    </>
  );
}
