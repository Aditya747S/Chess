import {
  Box,
  Button,
  Checkbox,
  Group,
  Loader,
  Modal,
  Paper,
  ScrollArea,
  Select,
  Stack,
  Text,
  TextInput,
  UnstyledButton,
} from "@mantine/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Chessground } from "@/chessground/Chessground";
import {
  loadEndgameLibrary,
  searchEndgameEntries,
  type EndgameSource,
  type EndgameSourceId,
} from "@/utils/endgameLibrary";
import type { IniEndingEntry } from "@/utils/trainingFormats";

export type EndgameLibraryStart = {
  title: string;
  fen: string;
  moves: string[];
};

function entryTitle(entry: IniEndingEntry, index: number): string {
  return entry.label || `${entry.section} · ${index + 1}`;
}

export function EndgameLibraryModal({
  opened,
  onClose,
  onStart,
}: {
  opened: boolean;
  onClose: () => void;
  onStart: (entry: EndgameLibraryStart, changeSides: boolean) => void;
}) {
  const { t } = useTranslation();
  const [sources, setSources] = useState<EndgameSource[] | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const [sourceId, setSourceId] = useState<EndgameSourceId | null>(null);
  const [sectionName, setSectionName] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [changeSides, setChangeSides] = useState(false);

  useEffect(() => {
    if (!opened || sources) return;
    let cancelled = false;
    setLoadFailed(false);
    loadEndgameLibrary()
      .then((loaded) => {
        if (cancelled) return;
        setSources(loaded);
        setSourceId((current) => current ?? loaded[0]?.id ?? null);
      })
      .catch(() => {
        if (!cancelled) setLoadFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [opened, sources]);

  const source = sources?.find((item) => item.id === sourceId) ?? sources?.[0] ?? null;

  const sections = useMemo(() => {
    if (!source) return [];
    return sectionName
      ? source.sections.filter((section) => section.name === sectionName)
      : source.sections;
  }, [source, sectionName]);

  const entries = useMemo(() => searchEndgameEntries(sections, query), [sections, query]);

  useEffect(() => {
    setSelectedIndex(0);
  }, [entries]);

  const selected = entries[selectedIndex] ?? null;

  const parentRef = useRef<HTMLDivElement>(null);
  const rowVirtualizer = useVirtualizer({
    count: entries.length,
    estimateSize: () => 32,
    getScrollElement: () => parentRef.current,
  });

  const startEntry = (entry: IniEndingEntry, index: number) => {
    onStart(
      {
        title: entryTitle(entry, index),
        fen: entry.fen,
        moves: entry.moves,
      },
      changeSides,
    );
    onClose();
  };

  const handleStart = () => {
    if (selected) startEntry(selected, selectedIndex);
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={600} size="sm" lts={0.2}>
          {t("Training.EndgameLibrary", { defaultValue: "Endgame Library" })}
        </Text>
      }
      size={760}
      radius="xs"
      centered
      padding="md"
    >
      {loadFailed ? (
        <Text size="sm" c="red">
          {t("Training.EndgameLibraryLoadFailed", {
            defaultValue: "Could not load the endgame library.",
          })}
        </Text>
      ) : !sources ? (
        <Group justify="center" py="xl">
          <Loader size="sm" />
        </Group>
      ) : sources.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("Training.NoEndgamePositions", { defaultValue: "No endgame positions found." })}
        </Text>
      ) : (
        <Stack gap="sm">
          <Group grow align="flex-end">
            <Select
              size="xs"
              radius="xs"
              label={t("Training.Source", { defaultValue: "Source" })}
              value={source?.id ?? null}
              onChange={(value) => {
                setSourceId(value as EndgameSourceId | null);
                setSectionName(null);
              }}
              data={(sources ?? []).map((item) => ({ value: item.id, label: item.label }))}
              allowDeselect={false}
            />
            <Select
              size="xs"
              radius="xs"
              label={t("Training.Section", { defaultValue: "Section" })}
              value={sectionName ?? ""}
              onChange={(value) => setSectionName(value || null)}
              data={[
                { value: "", label: t("Training.AllSections", { defaultValue: "All sections" }) },
                ...(source?.sections ?? []).map((section) => ({
                  value: section.name,
                  label: `${section.name} (${section.entries.length})`,
                })),
              ]}
              allowDeselect={false}
            />
            <TextInput
              size="xs"
              radius="xs"
              label={t("Training.SearchEndgames", { defaultValue: "Search" })}
              placeholder={t("Training.SearchEndgamesPlaceholder", {
                defaultValue: "Label, FEN or section",
              })}
              value={query}
              onChange={(event) => setQuery(event.currentTarget.value)}
            />
          </Group>

          <Group align="stretch" gap="md" wrap="nowrap">
            <Paper
              withBorder
              radius="xs"
              style={{
                flex: 1,
                minWidth: 0,
                display: "flex",
                flexDirection: "column",
                overflow: "hidden",
                background: "var(--ui-surface)",
              }}
            >
              <div
                style={{
                  padding: "6px 10px",
                  borderBottom: "1px solid var(--ui-border-subtle)",
                  background: "var(--ui-chrome)",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                }}
              >
                <Text size="xs" fw={600}>
                  {source?.label ?? ""}
                </Text>
                <Text size="11px" c="dimmed" ff="monospace">
                  {t("Training.Positions", { count: entries.length })}
                </Text>
              </div>
              {entries.length === 0 ? (
                <Text size="xs" c="dimmed" p="sm">
                  {t("Training.NoEndgamePositions", {
                    defaultValue: "No endgame positions found.",
                  })}
                </Text>
              ) : (
                <ScrollArea h={336} offsetScrollbars scrollbarSize={6} viewportRef={parentRef}>
                  <Box
                    style={{
                      height: rowVirtualizer.getTotalSize(),
                      width: "100%",
                      position: "relative",
                    }}
                  >
                    {rowVirtualizer.getVirtualItems().map((virtualRow) => {
                      const index = virtualRow.index;
                      const entry = entries[index];
                      const active = index === selectedIndex;
                      return (
                        <UnstyledButton
                          key={`${entry.section}:${entry.fen}:${index}`}
                          onClick={() => setSelectedIndex(index)}
                          onDoubleClick={() => startEntry(entry, index)}
                          style={{
                            position: "absolute",
                            top: 0,
                            left: 0,
                            width: "100%",
                            height: virtualRow.size,
                            transform: `translateY(${virtualRow.start}px)`,
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 8,
                            padding: "7px 10px",
                            borderBottom: "1px solid var(--ui-border-subtle)",
                            fontSize: 12.5,
                            fontWeight: active ? 600 : 400,
                            background: active ? "var(--ui-accent-soft)" : "transparent",
                            color: active ? "var(--ui-accent-ink)" : "var(--ui-ink)",
                          }}
                        >
                          <span
                            style={{
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                          >
                            {entryTitle(entry, index)}
                          </span>
                          <span
                            style={{
                              fontSize: 10.5,
                              fontFamily: "var(--ui-mono)",
                              color: active ? "var(--ui-accent-ink)" : "var(--ui-ink-muted)",
                              flex: "none",
                            }}
                          >
                            {entry.section}
                          </span>
                        </UnstyledButton>
                      );
                    })}
                  </Box>
                </ScrollArea>
              )}
            </Paper>

            <Stack gap="xs" w={268} style={{ flex: "none" }}>
              <div
                style={{
                  width: 268,
                  height: 268,
                  overflow: "hidden",
                  border: "1px solid var(--ui-border)",
                  display: "flex",
                  alignItems: "flex-end",
                }}
              >
                {selected ? (
                  <Chessground
                    fen={selected.fen}
                    orientation={changeSides ? "black" : "white"}
                    viewOnly
                    coordinates={false}
                    animation={{ enabled: false }}
                  />
                ) : (
                  <Stack align="center" justify="center" w="100%" h="100%" gap={4}>
                    <Text size="xs" c="dimmed">
                      {t("Training.NoEndgamePositions", {
                        defaultValue: "No endgame positions found.",
                      })}
                    </Text>
                  </Stack>
                )}
              </div>

              <Paper
                withBorder
                radius="xs"
                p="xs"
                style={{ background: "var(--ui-surface-subtle)" }}
              >
                {selected ? (
                  <Stack gap={4}>
                    <Text size="xs" fw={600} truncate>
                      {entryTitle(selected, selectedIndex)}
                    </Text>
                    <Text size="10.5px" c="dimmed" ff="monospace" style={{ wordBreak: "break-all" }}>
                      {selected.fen}
                    </Text>
                    {selected.moves.length > 0 && (
                      <Text size="10.5px" c="dimmed" ff="monospace" style={{ wordBreak: "break-word" }}>
                        {selected.moves.join(" ")}
                      </Text>
                    )}
                  </Stack>
                ) : (
                  <Text size="11px" c="dimmed">
                    {t("Training.NoEndgamePositions", {
                      defaultValue: "No endgame positions found.",
                    })}
                  </Text>
                )}
              </Paper>
            </Stack>
          </Group>

          <Group justify="space-between" align="center" pt={2}>
            <Checkbox
              size="xs"
              radius="xs"
              label={t("Training.ChangeSides")}
              checked={changeSides}
              onChange={(event) => setChangeSides(event.currentTarget.checked)}
            />
            <Group gap="xs">
              <Button variant="default" size="xs" radius="xs" onClick={onClose}>
                {t("Common.Cancel")}
              </Button>
              <Button size="xs" radius="xs" disabled={!selected} onClick={handleStart}>
                {t("Training.StartDrill")}
              </Button>
            </Group>
          </Group>
        </Stack>
      )}
    </Modal>
  );
}
