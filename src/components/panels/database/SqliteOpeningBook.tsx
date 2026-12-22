import { Badge, Group, ScrollArea, Stack, Text, TextInput, UnstyledButton } from "@mantine/core";
import { IconBook, IconSearch } from "@tabler/icons-react";
import { Chess } from "chessops";
import { parseSan } from "chessops/san";
import { useContext, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import openingTrainingData from "@/data/openingTraining.json";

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

function tokenizePgn(pgn: string): string[] {
  return pgn.split(/\s+/).filter((t) => t && !/^\d+\.+$/.test(t));
}

function getPlayedSans(root: { san: string | null; children: Array<{ san: string | null; children: any[] }> }, position: number[]): string[] {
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
  const root = useStore(store, (s: any) => s.root);
  const position = useStore(store, (s: any) => s.position);
  const makeMove = useStore(store, (s: any) => s.makeMove);

  const playedSans = useMemo(() => getPlayedSans(root, position), [root, position]);

  const { nextMoves, matchingLines } = useMemo(() => {
    const moveCounts = new Map<string, { san: string; count: number; eco: string; sampleName: string }>();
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
        (q
          ? entry.displayName.toLowerCase().includes(q) ||
            entry.eco.toLowerCase().includes(q) ||
            entry.pgn.toLowerCase().includes(q)
          : prefixMatch)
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
      if (idx >= playedSans.length && tokens.slice(0, playedSans.length).join(" ") === playedSans.join(" ")) {
        makeMove({ payload: tok, changePosition: true });
        break;
      }
      idx++;
    }
  };

  return (
    <Stack gap="xs" p="xs" style={{ height: "100%", minHeight: 0 }}>
      <Group justify="space-between" wrap="nowrap">
        <Group gap={6} wrap="nowrap">
          <IconBook size={15} />
          <Text size="xs" fw={700}>
            {t("Openings.SqliteBook")}
          </Text>
        </Group>
        <Badge size="xs" variant="light">
          150 lines • 3,641 ECO
        </Badge>
      </Group>

      <TextInput
        size="xs"
        leftSection={<IconSearch size={13} />}
        placeholder={t("Board.Database.FilterOpening")}
        value={query}
        onChange={(e) => setQuery(e.currentTarget.value)}
      />

      {nextMoves.length > 0 && !query.trim() && (
        <Stack gap={4}>
          <Text size="11px" fw={600} c="dimmed">
            {t("Openings.BookMoves")}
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
                  padding: "4px 8px",
                  borderRadius: 5,
                  border: "1px solid var(--ui-border)",
                  background: "var(--ui-surface)",
                  fontSize: 12,
                }}
              >
                <Text span fw={700} ff="monospace" size="xs">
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

      <ScrollArea style={{ flex: 1 }} offsetScrollbars scrollbarSize={6}>
        <Stack gap={3}>
          {matchingLines.map((item) => (
            <UnstyledButton
              key={item.id}
              onClick={() => playLine(item.pgn)}
              style={{
                padding: "6px 8px",
                borderRadius: 5,
                border: "1px solid var(--ui-border-subtle)",
                background: "var(--ui-surface)",
                textAlign: "left",
              }}
            >
              <Group justify="space-between" wrap="nowrap" gap="xs">
                <Text size="xs" fw={600} truncate>
                  {item.displayName}
                </Text>
                <Badge size="xs" variant="light" style={{ flex: "none" }}>
                  {item.eco}
                </Badge>
              </Group>
              <Text size="11px" c="dimmed" ff="monospace" truncate>
                {item.pgn}
              </Text>
            </UnstyledButton>
          ))}
          {matchingLines.length === 0 && (
            <Text size="xs" c="dimmed" ta="center" py="md">
              {t("Openings.NoBookLines")}
            </Text>
          )}
        </Stack>
      </ScrollArea>
    </Stack>
  );
}
