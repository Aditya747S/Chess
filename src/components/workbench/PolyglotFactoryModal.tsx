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
  Text,
  UnstyledButton,
} from "@mantine/core";
import {
  IconBinary,
  IconFileExport,
  IconFilePlus,
  IconGitMerge,
  IconTrash,
} from "@tabler/icons-react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { readFile, readTextFile, writeFile, writeTextFile } from "@tauri-apps/plugin-fs";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  bookToPgn,
  buildBook,
  mergeBooks,
  readPolyglotBook,
  writePolyglotBook,
  type BuiltBook,
  type PolyglotEntry,
} from "@/utils/polyglot";

const BIN_FILTER = [{ name: "Polyglot book", extensions: ["bin"] }];
const PGN_FILTER = [{ name: "PGN", extensions: ["pgn"] }];

export function PolyglotFactoryModal({
  opened,
  onClose,
}: {
  opened: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [pgnPaths, setPgnPaths] = useState<string[]>([]);
  const [bookPath, setBookPath] = useState<string | null>(null);
  const [bookEntries, setBookEntries] = useState<PolyglotEntry[] | null>(null);
  const [built, setBuilt] = useState<BuiltBook | null>(null);
  const [minGames, setMinGames] = useState<number | string>(1);
  const [minScore, setMinScore] = useState<number | string>(0);
  const [weighting, setWeighting] = useState<"weighted" | "uniform">("weighted");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = async (task: () => Promise<string>) => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      setStatus(await task());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const addPgnFiles = async () => {
    const selected = await open({ multiple: true, filters: PGN_FILTER });
    if (!selected) return;
    const list = Array.isArray(selected) ? selected : [selected];
    setPgnPaths((current) => [...new Set([...current, ...list])]);
  };

  const chooseBook = async () => {
    const selected = await open({ multiple: false, filters: BIN_FILTER });
    if (typeof selected !== "string") return;
    try {
      const entries = readPolyglotBook(await readFile(selected));
      setBookPath(selected);
      setBookEntries(entries);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const buildFromSources = async () => {
    if (pgnPaths.length === 0) throw new Error(t("PolyglotFactory.NoSources"));
    const texts = await Promise.all(pgnPaths.map((path) => readTextFile(path)));
    const book = buildBook(texts, {
      minGames: Number(minGames) || 1,
      minScore: Number(minScore) || 0,
      uniform: weighting === "uniform",
    });
    setBuilt(book);
    return book;
  };

  const createBook = () =>
    run(async () => {
      const book = await buildFromSources();
      const path = await save({ defaultPath: "opening-book.bin", filters: BIN_FILTER });
      if (!path) return t("PolyglotFactory.Cancelled");
      await writeFile(path, writePolyglotBook(book.entries));
      setBookPath(path);
      setBookEntries(book.entries);
      return t("PolyglotFactory.Created", { entries: book.entries.length });
    });

  const mergeBook = () =>
    run(async () => {
      if (!bookEntries) throw new Error(t("PolyglotFactory.NoBook"));
      const incoming = pgnPaths.length > 0 ? (await buildFromSources()).entries : [];
      const merged = mergeBooks([bookEntries, incoming], {
        uniform: weighting === "uniform",
      });
      const path = await save({ defaultPath: bookPath ?? "opening-book.bin", filters: BIN_FILTER });
      if (!path) return t("PolyglotFactory.Cancelled");
      await writeFile(path, writePolyglotBook(merged));
      setBookPath(path);
      setBookEntries(merged);
      return t("PolyglotFactory.Merged", { entries: merged.length });
    });

  const exportPgn = () =>
    run(async () => {
      if (!built) throw new Error(t("PolyglotFactory.BuildFirst"));
      const { pgn, skipped } = bookToPgn(built.entries, built.positions);
      if (!pgn) throw new Error(t("PolyglotFactory.NothingToExport"));
      const path = await save({ defaultPath: "opening-book.pgn", filters: PGN_FILTER });
      if (!path) return t("PolyglotFactory.Cancelled");
      await writeTextFile(path, pgn);
      return t("PolyglotFactory.Exported", { skipped });
    });

  const entryCount = built?.entries.length ?? bookEntries?.length ?? 0;

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Group gap={8}>
          <IconBinary size={18} />
          <Text fw={700} size="md">
            {t("PolyglotFactory.Title")}
          </Text>
        </Group>
      }
      size={700}
      centered
      padding="lg"
    >
      <Stack gap="md">
        <Group gap="xs">
          <Button
            size="xs"
            variant="light"
            leftSection={<IconFilePlus size={14} />}
            onClick={addPgnFiles}
          >
            {t("PolyglotFactory.AddPgn")}
          </Button>
          <Badge variant="light">
            {t("PolyglotFactory.SourceCount", { count: pgnPaths.length })}
          </Badge>
        </Group>

        {pgnPaths.length > 0 && (
          <ScrollArea.Autosize mah={120} offsetScrollbars>
            <Stack gap={4}>
              {pgnPaths.map((path) => (
                <Group
                  key={path}
                  gap={6}
                  wrap="nowrap"
                  justify="space-between"
                  px={8}
                  py={4}
                  style={{
                    border: "1px solid var(--ui-border-subtle)",
                    borderRadius: 5,
                    background: "var(--ui-surface)",
                  }}
                >
                  <Text size="xs" ff="monospace" truncate>
                    {path}
                  </Text>
                  <UnstyledButton
                    onClick={() =>
                      setPgnPaths((current) => current.filter((item) => item !== path))
                    }
                    aria-label={t("PolyglotFactory.Remove")}
                  >
                    <IconTrash size={14} />
                  </UnstyledButton>
                </Group>
              ))}
            </Stack>
          </ScrollArea.Autosize>
        )}

        <Group gap="md" align="flex-end" wrap="wrap">
          <NumberInput
            size="xs"
            w={130}
            min={1}
            label={t("PolyglotFactory.MinGames")}
            value={minGames}
            onChange={setMinGames}
          />
          <NumberInput
            size="xs"
            w={130}
            min={0}
            max={100}
            suffix="%"
            label={t("PolyglotFactory.MinScore")}
            value={minScore}
            onChange={setMinScore}
          />
          <Select
            size="xs"
            w={150}
            label={t("PolyglotFactory.Weighting")}
            value={weighting}
            onChange={(value) => value && setWeighting(value as "weighted" | "uniform")}
            allowDeselect={false}
            data={[
              { value: "weighted", label: t("PolyglotFactory.Weighted") },
              { value: "uniform", label: t("PolyglotFactory.Uniform") },
            ]}
          />
        </Group>

        <Group gap="xs" align="flex-end">
          <Button
            size="xs"
            variant="light"
            leftSection={<IconBinary size={14} />}
            onClick={chooseBook}
          >
            {t("PolyglotFactory.ChooseBook")}
          </Button>
          <Text size="xs" c="dimmed" ff="monospace" truncate style={{ flex: 1 }}>
            {bookPath ?? t("PolyglotFactory.NoBookSelected")}
          </Text>
        </Group>

        <Group gap={6}>
          <Badge size="sm" variant="light">
            {t("PolyglotFactory.EntryCount", { count: entryCount })}
          </Badge>
          {built && (
            <>
              <Badge size="sm" variant="light">
                {t("PolyglotFactory.PositionCount", {
                  count: built.positions.size,
                })}
              </Badge>
              <Badge size="sm" variant="light">
                {t("PolyglotFactory.GameCount", { count: built.games })}
              </Badge>
            </>
          )}
        </Group>

        {status && (
          <Alert color="green" variant="light" title={t("PolyglotFactory.Done")}>
            {status}
          </Alert>
        )}
        {error && (
          <Alert color="red" variant="light" title={t("PolyglotFactory.Failed")}>
            {error}
          </Alert>
        )}

        <Group justify="flex-end" gap="xs">
          <Button
            size="xs"
            variant="default"
            leftSection={<IconFileExport size={14} />}
            disabled={busy || !built}
            onClick={exportPgn}
          >
            {t("PolyglotFactory.ExportPgn")}
          </Button>
          <Button
            size="xs"
            variant="light"
            leftSection={<IconGitMerge size={14} />}
            loading={busy}
            disabled={!bookEntries}
            onClick={mergeBook}
          >
            {t("PolyglotFactory.Merge")}
          </Button>
          <Button
            size="xs"
            leftSection={<IconFilePlus size={14} />}
            loading={busy}
            onClick={createBook}
          >
            {t("PolyglotFactory.Create")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
