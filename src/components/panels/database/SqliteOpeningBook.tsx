import {
  ActionIcon,
  Badge,
  Divider,
  Group,
  Loader,
  ScrollArea,
  Select,
  Stack,
  Text,
  TextInput,
  UnstyledButton,
} from "@mantine/core";
import { IconBinary, IconBook, IconSearch } from "@tabler/icons-react";
import { Chess } from "chessops";
import { parseSan } from "chessops/san";
import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { PolyglotFactoryModal } from "@/components/workbench/PolyglotFactoryModal";
import openingTrainingData from "@/data/openingTraining.json";
import { positionFromFen } from "@/utils/chessops";
import {
  BUNDLED_BOOKS,
  bookMovesForPosition,
  DEFAULT_BUNDLED_BOOK_ID,
  loadBundledBook,
} from "@/utils/polyglotBook";
import type { PolyglotEntry } from "@/utils/polyglot";

type BookEntry = {
  id: number;
  family: string;
  variation: string;
  displayName: string;
  eco: string;
  pgn: string;
  isDetailed: boolean;
};

const ALL_ENTRIES = openingTrainingData as BookEntry[];
const BOOK_OPTIONS = BUNDLED_BOOKS.map((book) => ({ value: book.id, label: book.label }));

function tokenizePgn(pgn: string): string[] {
  return pgn.split(/\s+/).filter((t) => t && !/^\d+\.+$/.test(t));
}

function getPlayedSans(
  root: { san: string | null; children: Array<{ san: string | null; children: any[] }> },
  position: number[],
): string[] {
  const out: string[] = [];
  let node: any = root;
  for (const idx of position) {
    node = node.children?.[idx];
    if (!node) break;
    if (node.san) out.push(node.san);
  }
  return out;
}

export function SqliteOpeningBook() {
  const store = useContext(TreeStateContext);
  const [query, setQuery] = useState("");

  if (!store) return null;
  return <SqliteOpeningBookInner store={store} query={query} setQuery={setQuery} />;
}

function SqliteOpeningBookInner({
  store,
  query,
  setQuery,
}: {
  store: any;
  query: string;
  setQuery: (q: string) => void;
}) {
  const { t } = useTranslation();
  const [factoryOpen, setFactoryOpen] = useState(false);
  const root = useStore(store, (s: any) => s.root);
  const position = useStore(store, (s: any) => s.position);
  const makeMove = useStore(store, (s: any) => s.makeMove);
  const fen = useStore(store, (s: any) => s.currentNode().fen);

  const [bookId, setBookId] = useState(DEFAULT_BUNDLED_BOOK_ID);
  const [bookEntries, setBookEntries] = useState<PolyglotEntry[] | null>(null);
  const [bookError, setBookError] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setBookEntries(null);
    setBookError(false);
    loadBundledBook(bookId)
      .then((entries) => {
        if (!cancelled) setBookEntries(entries);
      })
      .catch(() => {
        if (!cancelled) setBookError(true);
      });
    return () => {
      cancelled = true;
    };
  }, [bookId]);

  const pos = useMemo(() => positionFromFen(fen)[0], [fen]);
  const bookMoves = useMemo(
    () => (pos && bookEntries ? bookMovesForPosition(pos, bookEntries) : []),
    [pos, bookEntries],
  );

  const playedSans = useMemo(() => getPlayedSans(root, position), [root, position]);

  const { nextMoves, matchingLines } = useMemo(() => {
    const moveCounts = new Map<
      string,
      { san: string; count: number; eco: string; sampleName: string }
    >();
    const q = query.trim().toLowerCase();
    const lines: BookEntry[] = [];

    for (const entry of ALL_ENTRIES) {
      const tokens = tokenizePgn(entry.pgn);
      let prefixMatch = playedSans.length <= tokens.length;
      if (prefixMatch) {
        for (let i = 0; i < playedSans.length; i++) {
          if (tokens[i] !== playedSans[i]) {
            prefixMatch = false;
            break;
          }
        }
      }

      if (prefixMatch && playedSans.length < tokens.length) {
        const nextSan = tokens[playedSans.length];
        const cur = moveCounts.get(nextSan);
        if (cur) {
          cur.count++;
        } else {
          moveCounts.set(nextSan, {
            san: nextSan,
            count: 1,
            eco: entry.eco,
            sampleName: entry.displayName,
          });
        }
      }

      if (
        q
          ? entry.displayName.toLowerCase().includes(q) ||
            entry.eco.toLowerCase().includes(q) ||
            entry.pgn.toLowerCase().includes(q)
          : prefixMatch
      ) {
        lines.push(entry);
      }
    }

    const sortedMoves = Array.from(moveCounts.values()).sort(
      (a, b) => b.count - a.count || a.san.localeCompare(b.san),
    );
    return { nextMoves: sortedMoves, matchingLines: lines.slice(0, 40) };
  }, [playedSans, query]);

  const playBookMove = (san: string) => {
    makeMove({ payload: san, changePosition: true });
  };

  const playLine = (pgn: string) => {
    const tokens = tokenizePgn(pgn);
    const pos = Chess.default();
    let idx = 0;
    for (const tok of tokens) {
      const mv = parseSan(pos, tok);
      if (!mv) break;
      pos.play(mv);
      if (
        idx >= playedSans.length &&
        tokens.slice(0, playedSans.length).join(" ") === playedSans.join(" ")
      ) {
        makeMove({ payload: tok, changePosition: true });
        break;
      }
      idx++;
    }
  };

  return (
    <ScrollArea h="100%" offsetScrollbars scrollbarSize={8}>
      <Stack gap="sm" p="sm">
      <Group justify="space-between" wrap="nowrap" gap="xs">
        <Group gap={6} wrap="nowrap" miw={0}>
          <IconBook size={16} />
          <Text size="sm" fw={700} truncate>
            {t("Openings.SqliteBook")}
          </Text>
        </Group>
        <Group gap={6} wrap="nowrap">
          <Badge size="sm" variant="light">
            {matchingLines.length}
          </Badge>
          <ActionIcon
            size="sm"
            variant="subtle"
            title={t("PolyglotFactory.Open")}
            aria-label={t("PolyglotFactory.Open")}
            onClick={() => setFactoryOpen(true)}
          >
            <IconBinary size={15} />
          </ActionIcon>
        </Group>
      </Group>

      <TextInput
        size="sm"
        leftSection={<IconSearch size={14} />}
        placeholder={t("Board.Database.FilterOpening")}
        value={query}
        onChange={(e) => setQuery(e.currentTarget.value)}
      />

      <Select
        size="sm"
        label={t("Openings.PolyglotBook", { defaultValue: "Polyglot book" })}
        data={BOOK_OPTIONS}
        value={bookId}
        onChange={(value) => value && setBookId(value)}
        allowDeselect={false}
        searchable
      />

      <Stack gap={4}>
        <Text size="xs" fw={600} c="dimmed">
          {t("Openings.BookMoves", { defaultValue: "Book moves" })}
        </Text>
        {bookError ? (
          <Text size="xs" c="red">
            {t("Openings.BookLoadError", { defaultValue: "Could not load this book." })}
          </Text>
        ) : !bookEntries ? (
          <Group gap={6}>
            <Loader size="xs" />
            <Text size="xs" c="dimmed">
              {t("Openings.BookLoading", { defaultValue: "Loading book…" })}
            </Text>
          </Group>
        ) : bookMoves.length === 0 ? (
          <Text size="xs" c="dimmed">
            {t("Openings.NoBookMove", { defaultValue: "No book move for this position." })}
          </Text>
        ) : (
          <Group gap={6} wrap="wrap">
            {bookMoves.map((m) => (
              <UnstyledButton
                key={`${m.move.from}-${m.move.to}-${m.move.promotion ?? ""}`}
                onClick={() => makeMove({ payload: m.san, changePosition: true })}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 6,
                  padding: "5px 10px",
                  borderRadius: 6,
                  border: "1px solid var(--ui-border)",
                  background: "var(--ui-surface)",
                }}
              >
                <Text span fw={700} ff="monospace" size="sm">
                  {m.san}
                </Text>
                <Badge size="xs" variant="light">
                  {m.percent.toFixed(1)}%
                </Badge>
              </UnstyledButton>
            ))}
          </Group>
        )}
      </Stack>

      {nextMoves.length > 0 && !query.trim() && (
        <Stack gap={4}>
          <Text size="xs" fw={600} c="dimmed">
            {t("Openings.NextInLine", { defaultValue: "Next moves in lines" })}
          </Text>
          <Group gap={6} wrap="wrap">
            {nextMoves.map((m) => (
              <UnstyledButton
                key={m.san}
                onClick={() => playBookMove(m.san)}
                title={`${m.sampleName} (${m.eco})`}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 6,
                  padding: "5px 10px",
                  borderRadius: 6,
                  border: "1px solid var(--ui-border)",
                  background: "var(--ui-surface)",
                }}
              >
                <Text span fw={700} ff="monospace" size="sm">
                  {m.san}
                </Text>
                <Badge size="xs" variant="light">
                  {m.count}
                </Badge>
              </UnstyledButton>
            ))}
          </Group>
        </Stack>
      )}

      <Divider />

      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" fw={600} c="dimmed">
          {t("Openings.MatchingLines", { defaultValue: "Lines" })}
        </Text>
        <Text size="xs" c="dimmed">
          {matchingLines.length}
        </Text>
      </Group>

      <Stack gap={6}>
        {matchingLines.map((item) => (
          <UnstyledButton
            key={item.id}
            onClick={() => playLine(item.pgn)}
            style={{
              padding: "8px 10px",
              borderRadius: 8,
              border: "1px solid var(--ui-border-subtle)",
              background: "var(--ui-surface)",
              textAlign: "left",
            }}
          >
            <Group justify="space-between" wrap="nowrap" gap="xs" mb={2}>
              <Text size="sm" fw={600} truncate>
                {item.displayName}
              </Text>
              <Badge size="sm" variant="light" style={{ flex: "none" }}>
                {item.eco}
              </Badge>
            </Group>
            <Text size="xs" c="dimmed" ff="monospace" lineClamp={2}>
              {item.pgn}
            </Text>
          </UnstyledButton>
        ))}
        {matchingLines.length === 0 && (
          <Text size="sm" c="dimmed" ta="center" py="md">
            {t("Openings.NoBookLines")}
          </Text>
        )}
      </Stack>
      <PolyglotFactoryModal opened={factoryOpen} onClose={() => setFactoryOpen(false)} />
      </Stack>
    </ScrollArea>
  );
}
