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
  Select,
  Stack,
  Text,
} from "@mantine/core";
import { notifications } from "@mantine/notifications";
import { IconAlertCircle, IconCopy, IconPlayerPlay, IconPlayerStop } from "@tabler/icons-react";
import { useAtomValue } from "jotai";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type DeepAnalysisNode, type DeepAnalysisOptions } from "@/bindings";
import { useProgress } from "@/hooks/useProgress";
import { variantInfo, rulesFromVariant } from "@/utils/variants";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import { enginesAtom } from "@/state/atoms";
import { unwrap } from "@/utils/unwrap";
import { formatScore } from "@/utils/score";

type Props = { opened: boolean; onClose: () => void; fen: string; moves: string[] };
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
};

export default function DeepAnalysisModal({
  opened,
  onClose,
  fen,
  moves,
  variant,
}: Props & { variant?: string | null }) {
  const { t } = useTranslation();
  const engines = useAtomValue(enginesAtom) ?? [];
  const localEngines = useMemo(() => engines.filter((e) => e.type === "local"), [engines]);
  const [selected, setSelected] = useState<string[]>([]);
  const [multiple, setMultiple] = useState(false);
  const [options, setOptions] = useState<DeepAnalysisOptions>(defaults);
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState(0);
  const [results, setResults] = useState<
    { engine: string; nodes: DeepAnalysisNode[]; truncated: boolean }[]
  >([]);
  const [error, setError] = useState("");
  const [unsupportedEngines, setUnsupportedEngines] = useState<string[]>([]);
  const [checkingSupport, setCheckingSupport] = useState(false);
  const [runId, setRunId] = useState(() => `deep-analysis-${crypto.randomUUID()}`);
  const [activeEngine, setActiveEngine] = useState<{
    id: string;
    name: string;
    index: number;
    total: number;
  } | null>(null);
  const activeProgress = useProgress(activeEngine ? `${runId}-${activeEngine.id}` : "");
  const variantLabel = variantInfo(variant).label;
  const variantNeedsEngine = variantInfo(variant).engine === "variant";

  useEffect(() => {
    if (!opened) {
      setRunning(false);
      setProgress(0);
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

  const run = async () => {
    if (running) return;
    const chosen = localEngines.filter((e) => selected.includes(e.id));
    if (!chosen.length) return;
    const id = `deep-analysis-${crypto.randomUUID()}`;
    setRunId(id);
    setRunning(true);
    setError("");
    setResults([]);
    setProgress(0);
    try {
      const all: { engine: string; nodes: DeepAnalysisNode[]; truncated: boolean }[] = [];
      for (let i = 0; i < chosen.length; i++) {
        const engine = chosen[i];
        setActiveEngine({ id: engine.id, name: engine.name, index: i + 1, total: chosen.length });
        const uciOptions = (engine.settings ?? [])
          .filter((setting) => setting.value != null)
          .map(({ name, value }) => ({ name, value: String(value) }));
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
            options,
            uciOptions,
          ),
        );
        all.push({ engine: engine.name, ...response });
        setResults([...all]);
        setProgress(Math.round(((i + 1) / chosen.length) * 100));
      }
    } catch (e) {
      const message = String(e);
      if (!message.includes("Analysis cancelled")) setError(message);
    } finally {
      setActiveEngine(null);
      setRunning(false);
    }
  };

  const stop = async () => {
    try {
      await Promise.all(selected.map((id) => commands.cancelAnalysis(`${runId}-${id}`)));
    } finally {
      setRunning(false);
    }
  };

  const copyResults = async () => {
    const text = results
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

  return (
    <Modal
      opened={opened}
      onClose={() => {
        if (running) return;
        onClose();
      }}
      title={
        <Group gap="xs">
          <Text fw={700}>{t("DeepAnalysis.Title")}</Text>
          {variantInfo(variant).key !== "standard" && (
            <Badge size="xs" variant="light" color="blue">
              {variantLabel}
            </Badge>
          )}
          <Badge size="xs" variant="light">
            {t("DeepAnalysis.MaxTreeNodes", { count: estimatedPositions.toLocaleString() })}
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
          <Checkbox
            label={t("DeepAnalysis.MultipleEngines")}
            checked={multiple}
            disabled={running}
            onChange={(e) => {
              const checked = e.currentTarget.checked;
              setMultiple(checked);
              if (!checked) setSelected((prev) => prev.slice(0, 1));
            }}
          />
        </Group>
        <Select
          label={t("DeepAnalysis.LocalEngines")}
          placeholder={t("DeepAnalysis.ChooseLocalEngine")}
          data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
          value={multiple ? undefined : (selected[0] ?? null)}
          onChange={(v) => setSelected(v ? [v] : [])}
          disabled={multiple || running}
        />
        {multiple && (
          <MultiSelect
            label={t("DeepAnalysis.Engines")}
            placeholder={t("DeepAnalysis.SelectEngines")}
            data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
            value={selected}
            onChange={setSelected}
            disabled={running}
          />
        )}
        {localEngines.length === 0 && (
          <Alert color="blue" variant="light" icon={<IconAlertCircle size={16} />}>
            {t("DeepAnalysis.NoLocalEngines")}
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
        {results.length > 0 && (
          <Paper withBorder p="xs" radius="md">
            <ScrollArea h={240} type="auto">
              <Stack gap="xs">
                {results.flatMap((result) => [
                  <Group key={`${result.engine}-head`} justify="space-between">
                    <Text fw={700} size="sm">
                      {result.engine}
                    </Text>
                    <Badge size="xs" color={result.truncated ? "orange" : "teal"} variant="light">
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
                        <Text key={line.multipv} size="xs" c="dimmed" ff="monospace">
                          {line.multipv}. {line.sanMoves.join(" ")}
                        </Text>
                      ))}
                    </div>
                  )),
                ])}
              </Stack>
            </ScrollArea>
          </Paper>
        )}
        <Group justify="space-between">
          <Button variant="default" onClick={onClose} disabled={running}>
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
                disabled={!selected.length || checkingSupport || unsupportedEngines.length > 0}
              >
                {t("DeepAnalysis.StartAnalysis")}
              </Button>
            )}
          </Group>
        </Group>
      </Stack>
    </Modal>
  );
}
