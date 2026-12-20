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
import { commands, type DeepAnalysisNode, type DeepAnalysisOptions } from "@/bindings";
import { rulesFromVariant } from "@/utils/variants";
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
  const runId = useMemo(() => `deep-analysis-${crypto.randomUUID()}`, [opened]);

  useEffect(() => {
    if (!opened) {
      setRunning(false);
      setProgress(0);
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

  const estimatedPositions = useMemo(() => {
    let total = 1;
    let level = 1;
    for (const f of options.branchFactors) {
      level *= Math.max(1, f);
      total += level;
    }
    return total;
  }, [options.branchFactors]);

  const run = async () => {
    const chosen = localEngines.filter((e) => selected.includes(e.id));
    if (!chosen.length) return;
    setRunning(true);
    setError("");
    setResults([]);
    setProgress(0);
    try {
      const all: { engine: string; nodes: DeepAnalysisNode[]; truncated: boolean }[] = [];
      for (let i = 0; i < chosen.length; i++) {
        const engine = chosen[i];
        const uciOptions = (engine.settings ?? [])
          .filter((setting) => setting.value != null)
          .map(({ name, value }) => ({ name, value: String(value) }));
        const rules = rulesFromVariant(variant);
        if (rules !== "chess") {
          const existing = uciOptions.findIndex((o) => o.name.toLowerCase() === "uci_variant");
          const variantOption = { name: "UCI_Variant", value: rules };
          if (existing >= 0) uciOptions[existing] = variantOption;
          else uciOptions.push(variantOption);
        }
        const response = unwrap(
          await commands.deepAnalyze(
            `${runId}-${engine.id}`,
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
      setError(String(e));
    } finally {
      setRunning(false);
    }
  };

  const stop = async () => {
    await Promise.all(selected.map((id) => commands.cancelAnalysis(`${runId}-${id}`)));
    setRunning(false);
  };

  const copyResults = async () => {
    const text = results
      .map((r) => {
        const header = `=== ${r.engine}${r.truncated ? " (node limit reached)" : ""} ===`;
        const lines = r.nodes.map((node) => {
          const prefix = node.path.length ? node.path.join(" ") : "Root";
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
      title: "Copied",
      message: "Deep analysis tree copied to clipboard.",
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
          <Text fw={700}>Deep Analysis</Text>
          <Badge size="xs" variant="light">
            ~{estimatedPositions.toLocaleString()} max tree nodes
          </Badge>
        </Group>
      }
      size="min(900px, 94vw)"
      centered
    >
      <Stack gap="sm">
        <Radio.Group
          label="Search limit"
          value={options.searchMode}
          onChange={(v) => update("searchMode", v)}
        >
          <Group mt={6}>
            <Radio value="totalTime" label="Total time" />
            <Radio value="time" label="Time per position" />
            <Radio value="depth" label="Depth" />
          </Group>
        </Radio.Group>
        <Group grow align="end">
          {options.searchMode === "totalTime" ? (
            <NumberInput
              label="Total minutes"
              min={1}
              max={10080}
              value={options.totalTimeMinutes}
              onChange={(v) => update("totalTimeMinutes", Number(v) || 1)}
            />
          ) : options.searchMode === "time" ? (
            <NumberInput
              label="Seconds per position"
              min={1}
              max={3600}
              value={options.timeSeconds}
              onChange={(v) => update("timeSeconds", Number(v) || 1)}
            />
          ) : (
            <NumberInput
              label="Depth (moves)"
              min={1}
              max={100}
              value={options.depthMoves}
              onChange={(v) => update("depthMoves", Number(v) || 1)}
            />
          )}
          {options.searchMode === "time" && (
            <NumberInput
              label="Extra root seconds"
              min={0}
              max={3600}
              value={options.rootExtraTimeSeconds}
              onChange={(v) => update("rootExtraTimeSeconds", Number(v) || 0)}
            />
          )}
          {options.searchMode === "depth" && (
            <NumberInput
              label="Extra root depth"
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
              label={`Branching at ply ${i + 1}`}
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
            label="Branch side"
            data={[
              { value: "white", label: "White" },
              { value: "black", label: "Black" },
              { value: "both", label: "Both" },
            ]}
            value={options.branchSide}
            onChange={(v) => update("branchSide", v ?? "both")}
          />
          <NumberInput
            label="Variation length (plies)"
            min={1}
            max={12}
            value={options.variationLength}
            onChange={(v) => update("variationLength", Number(v) || 1)}
          />
          <NumberInput
            label="Evaluation window (cp)"
            min={0}
            max={5000}
            value={options.evalWindowCp}
            onChange={(v) => update("evalWindowCp", Number(v) || 0)}
          />
        </Group>
        <Group gap="lg">
          <Checkbox
            label="Cut lines outside evaluation window"
            checked={options.cutBadLines}
            onChange={(e) => update("cutBadLines", e.currentTarget.checked)}
          />
          <Checkbox
            label="Analyze with multiple engines"
            checked={multiple}
            onChange={(e) => setMultiple(e.currentTarget.checked)}
          />
        </Group>
        <Select
          label="Local engine(s)"
          placeholder="Choose an installed local engine"
          data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
          value={multiple ? undefined : (selected[0] ?? null)}
          onChange={(v) => setSelected(v ? [v] : [])}
          disabled={multiple}
        />
        {multiple && (
          <MultiSelect
            label="Engines"
            placeholder="Select engines"
            data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
            value={selected}
            onChange={setSelected}
          />
        )}
        {localEngines.length === 0 && (
          <Alert color="blue" variant="light" icon={<IconAlertCircle size={16} />}>
            No local UCI engines are configured. Add one in Engine settings (desktop app) to run
            Deep Analysis.
          </Alert>
        )}
        {running && <Progress value={progress} animated />}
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
                      {result.nodes.length} nodes
                      {result.truncated ? " · limit reached" : ""}
                    </Badge>
                  </Group>,
                  ...result.nodes.map((node, ni) => (
                    <div key={`${result.engine}-${ni}`}>
                      <Text size="sm" fw={600}>
                        {node.path.length ? `${node.path.join(" ")} · ` : "Root · "}
                        {node.best[0] ? formatScore(node.best[0].score.value) : "—"} · depth{" "}
                        {node.best[0]?.depth ?? 0}
                        {node.cutLines > 0 ? ` · ${node.cutLines} cut` : ""}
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
            Close
          </Button>
          <Group gap="xs">
            {results.length > 0 && !running && (
              <Button
                variant="light"
                leftSection={<IconCopy size={14} />}
                onClick={() => void copyResults()}
              >
                Copy Tree
              </Button>
            )}
            {running ? (
              <Button
                color="red"
                leftSection={<IconPlayerStop size={14} />}
                onClick={() => void stop()}
              >
                Stop
              </Button>
            ) : (
              <Button
                leftSection={<IconPlayerPlay size={14} />}
                onClick={() => void run()}
                disabled={!selected.length}
              >
                Start analysis
              </Button>
            )}
          </Group>
        </Group>
      </Stack>
    </Modal>
  );
}
