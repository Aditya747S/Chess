import {
  Alert,
  Badge,
  Button,
  Group,
  Modal,
  NumberInput,
  ScrollArea,
  Select,
  Stack,
  Table,
  Text,
  Textarea,
} from "@mantine/core";
import { IconAlertCircle, IconPlayerPlay } from "@tabler/icons-react";
import { invoke } from "@tauri-apps/api/core";
import { useAtomValue } from "jotai";
import { useMemo, useState } from "react";
import type { EngineOption } from "@/bindings";
import { enginesAtom } from "@/state/atoms";
import type { LocalEngine } from "@/utils/engines";
import { isEpdHit, parseEpd } from "@/utils/epd";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import { type VariantKey, rulesFromVariant, variantInfo, VARIANTS } from "@/utils/variants";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const SAMPLE_EPD = `r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - bm Qxf7#; id "Scholar Mate";
6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - bm Rd8#; id "Back Rank";`;

interface TestResultRow {
  id: string;
  expected: string;
  played: string;
  hit: boolean;
}

export function TestSuiteModal({
  opened,
  onClose,
}: {
  opened: boolean;
  onClose: () => void;
}) {
  const engines = useAtomValue(enginesAtom);
  const localEngine = useMemo(
    () =>
      (engines ?? []).find((e): e is LocalEngine => e.type === "local" && Boolean(e.loaded)) ??
      (engines ?? []).find((e): e is LocalEngine => e.type === "local") ??
      null,
    [engines],
  );

  const [epdText, setEpdText] = useState(SAMPLE_EPD);
  const [movetimeMs, setMovetimeMs] = useState(1000);
  const [variant, setVariant] = useState<VariantKey>("standard");
  const [running, setRunning] = useState(false);
  const [results, setResults] = useState<TestResultRow[]>([]);
  const [error, setError] = useState<string | null>(null);

  const entries = useMemo(() => parseEpd(epdText), [epdText]);

  const handleRun = async () => {
    if (!IS_TAURI || !localEngine) return;
    if (!(await engineCanPlayVariant(localEngine, variant))) {
      setError(
        `${localEngine.name} does not advertise support for ${variantInfo(variant).label}.`,
      );
      return;
    }
    setRunning(true);
    setError(null);
    const out: TestResultRow[] = [];
    try {
      const rules = rulesFromVariant(variant);
      const options: EngineOption[] = [
        ...(localEngine.settings ?? [])
          .filter((s) => s.name !== "MultiPV" && s.name.toLowerCase() !== "uci_variant")
          .map((s) => ({
            name: s.name,
            value: s.value?.toString() ?? "",
          })),
        ...(rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }]),
      ];

      for (const entry of entries) {
        const res = await invoke<{ moves: { san: string }[] }>("analyze_all_moves", {
          fen: entry.fen,
          enginePath: localEngine.path,
          options,
          limit: 1,
          movetimeMs,
          depth: null,
        });
        const played = res.moves[0]?.san ?? "—";
        out.push({
          id: entry.id,
          expected:
            entry.bestMoves.length > 0
              ? `bm ${entry.bestMoves.join(" ")}`
              : `am ${entry.avoidMoves.join(" ")}`,
          played,
          hit: played !== "—" && isEpdHit(entry, played),
        });
        setResults([...out]);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setRunning(false);
    }
  };

  const hits = results.filter((r) => r.hit).length;

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Group gap="xs">
          <Text fw={700} size="md">
            EPD Test Suite Runner
          </Text>
          {results.length > 0 && (
            <Badge size="xs" color={hits === results.length ? "green" : "blue"} variant="light">
              {hits} / {results.length} passed
            </Badge>
          )}
        </Group>
      }
      size={640}
      centered
      padding="lg"
    >
      <Stack gap="sm">
        {(!IS_TAURI || !localEngine) && (
          <Alert icon={<IconAlertCircle size={16} />} color="blue" title="Desktop UCI engine required">
            EPD test suite execution runs through your local UCI engine in the desktop app. No
            simulated results are shown.
          </Alert>
        )}

        {error && (
          <Alert icon={<IconAlertCircle size={16} />} color="red" title="Error">
            {error}
          </Alert>
        )}

        <Textarea
          label={`EPD positions (${entries.length} parsed)`}
          description="One EPD line per position using bm (best move) or am (avoid move)."
          minRows={4}
          maxRows={7}
          styles={{ input: { fontFamily: "var(--ui-mono)", fontSize: 12 } }}
          value={epdText}
          onChange={(e) => setEpdText(e.currentTarget.value)}
        />

        <Group align="flex-end" gap="sm">
          <Select
            size="xs"
            label="Variant"
            data={VARIANTS.map((item) => ({ value: item.key, label: item.label }))}
            value={variant}
            onChange={(v) => setVariant((v as VariantKey | null) ?? "standard")}
            w={220}
          />
          <NumberInput
            size="xs"
            label="Time per position (ms)"
            min={200}
            max={10000}
            step={200}
            value={movetimeMs}
            onChange={(v) => setMovetimeMs(typeof v === "number" ? v : 1000)}
            w={180}
          />
          <Button
            size="xs"
            leftSection={<IconPlayerPlay size={13} />}
            loading={running}
            disabled={!IS_TAURI || !localEngine || entries.length === 0}
            onClick={() => void handleRun()}
          >
            Run Suite
          </Button>
        </Group>

        {results.length > 0 && (
          <ScrollArea h={200} offsetScrollbars scrollbarSize={6}>
            <Table striped fz="xs">
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>ID</Table.Th>
                  <Table.Th>Expected</Table.Th>
                  <Table.Th>Engine Move</Table.Th>
                  <Table.Th>Result</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {results.map((r, i) => (
                  <Table.Tr key={`${r.id}-${i}`}>
                    <Table.Td>{r.id}</Table.Td>
                    <Table.Td ff="monospace">{r.expected}</Table.Td>
                    <Table.Td ff="monospace">{r.played}</Table.Td>
                    <Table.Td>
                      <Badge size="xs" color={r.hit ? "green" : "red"} variant="light">
                        {r.hit ? "Hit" : "Miss"}
                      </Badge>
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </ScrollArea>
        )}

        <Group justify="flex-end">
          <Button variant="default" size="sm" onClick={onClose}>
            Close
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
