import {
  Badge,
  Button,
  Checkbox,
  Group,
  Modal,
  NumberInput,
  ScrollArea,
  Select,
  Stack,
  Text,
  TextInput,
  Tooltip,
  UnstyledButton,
} from "@mantine/core";
import { IconSearch } from "@tabler/icons-react";
import { Chess } from "chessops";
import { makeFen } from "chessops/fen";
import { parseSan } from "chessops/san";
import { useSetAtom } from "jotai";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Chessground } from "@/chessground/Chessground";
import openingTrainingData from "@/data/openingTraining.json";
import { decodeHtmlEntities } from "@/utils/htmlEntities";
import { openingTrainingOptionsAtom, type OpponentMode } from "@/utils/openingTraining";

export type OpeningTrainingEntry = {
  id: number;
  family: string;
  variation: string;
  displayName: string;
  eco: string;
  pgn: string;
  isDetailed: boolean;
};

const ALL_ENTRIES = openingTrainingData as OpeningTrainingEntry[];

function computePosition(pgn: string): { fen: string; sans: string[] } {
  const pos = Chess.default();
  const sans: string[] = [];
  const tokens = pgn.split(/\s+/).filter((t) => t && !/^\d+\.+$/.test(t));
  for (const tok of tokens) {
    const move = parseSan(pos, tok);
    if (!move) break;
    pos.play(move);
    sans.push(tok);
  }
  return { fen: makeFen(pos.toSetup()), sans };
}

export function OpeningTrainingModal({
  opened,
  onClose,
  onStart,
}: {
  opened: boolean;
  onClose: () => void;
  onStart: (opts: {
    entry: OpeningTrainingEntry;
    learnMoves: boolean;
    changeSides: boolean;
    detailed: boolean;
    sans: string[];
    bookId: string | null;
    opponentMode: OpponentMode;
    strictTopMove: boolean;
    mandatoryPlies: number;
  }) => void;
}) {
  const { t } = useTranslation();
  const [learnMoves, setLearnMoves] = useState(false);
  const [changeSides, setChangeSides] = useState(false);
  const [detailed, setDetailed] = useState(false);
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<number>(ALL_ENTRIES[0]?.id ?? 1);
  const [opponentMode, setOpponentMode] = useState<OpponentMode>("line");
  const [bookScope, setBookScope] = useState<"all" | "family">("all");
  const [strictTopMove, setStrictTopMove] = useState(false);
  const [mandatoryPlies, setMandatoryPlies] = useState(0);
  const setTrainingOptions = useSetAtom(openingTrainingOptionsAtom);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return ALL_ENTRIES.filter((item) => {
      if (!detailed && item.isDetailed) return false;
      if (!q) return true;
      return (
        item.displayName.toLowerCase().includes(q) ||
        item.eco.toLowerCase().includes(q) ||
        item.pgn.toLowerCase().includes(q)
      );
    });
  }, [detailed, query]);

  const selected = filtered.find((item) => item.id === selectedId) ?? filtered[0];

  const { fen, sans } = useMemo(
    () =>
      selected
        ? computePosition(selected.pgn)
        : { fen: makeFen(Chess.default().toSetup()), sans: [] as string[] },
    [selected],
  );

  const handleConfirm = () => {
    if (!selected) return;
    const options = {
      bookId: bookScope === "family" ? selected.family : null,
      opponentMode,
      strictTopMove,
      mandatoryPlies,
    };
    setTrainingOptions(options);
    onStart({
      entry: selected,
      learnMoves,
      changeSides,
      detailed,
      sans,
      ...options,
    });
    onClose();
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={700} size="md">
          {t("OpeningTraining.Title")}
        </Text>
      }
      size={760}
      centered
      padding="lg"
    >
      <Stack gap="md">
        {/* Clean single-row toggle bar for the 3 training options */}
        <Group
          gap="xl"
          px="md"
          py={10}
          style={{
            border: "1px solid var(--ui-border)",
            borderRadius: 8,
            background: "var(--ui-surface-subtle)",
          }}
        >
          <Tooltip label={t("OpeningTraining.LearnMovesHint")} openDelay={250} position="bottom">
            <div>
              <Checkbox
                size="sm"
                label={t("OpeningTraining.LearnMoves")}
                checked={learnMoves}
                onChange={(e) => setLearnMoves(e.currentTarget.checked)}
              />
            </div>
          </Tooltip>
          <Tooltip label={t("OpeningTraining.ChangeSidesHint")} openDelay={250} position="bottom">
            <div>
              <Checkbox
                size="sm"
                label={t("OpeningTraining.ChangeSides")}
                checked={changeSides}
                onChange={(e) => setChangeSides(e.currentTarget.checked)}
              />
            </div>
          </Tooltip>
          <Tooltip label={t("OpeningTraining.DetailedHint")} openDelay={250} position="bottom">
            <div>
              <Checkbox
                size="sm"
                label={t("OpeningTraining.Detailed")}
                checked={detailed}
                onChange={(e) => setDetailed(e.currentTarget.checked)}
              />
            </div>
          </Tooltip>
        </Group>

        {/* Book-driven training options; defaults keep the main-line behavior */}
        <Group
          gap="md"
          px="md"
          py={10}
          align="flex-end"
          style={{
            border: "1px solid var(--ui-border)",
            borderRadius: 8,
            background: "var(--ui-surface-subtle)",
          }}
        >
          <Select
            size="xs"
            w={176}
            label={t("OpeningTraining.OpponentMode")}
            value={opponentMode}
            onChange={(value) => value && setOpponentMode(value as OpponentMode)}
            allowDeselect={false}
            data={[
              { value: "line", label: t("OpeningTraining.OpponentModeLine") },
              { value: "uniform", label: t("OpeningTraining.OpponentModeUniform") },
              { value: "proportional", label: t("OpeningTraining.OpponentModeProportional") },
              { value: "top", label: t("OpeningTraining.OpponentModeTop") },
            ]}
          />
          <Select
            size="xs"
            w={190}
            label={t("OpeningTraining.BookSource")}
            value={bookScope}
            onChange={(value) => value && setBookScope(value as "all" | "family")}
            allowDeselect={false}
            data={[
              { value: "all", label: t("OpeningTraining.BookAllLines") },
              {
                value: "family",
                label: t("OpeningTraining.BookSelectedFamily", {
                  family: decodeHtmlEntities(selected?.family ?? ""),
                }),
                disabled: !selected,
              },
            ]}
          />
          <NumberInput
            size="xs"
            w={124}
            label={t("OpeningTraining.MandatoryPlies")}
            min={0}
            max={sans.length}
            clampBehavior="strict"
            value={mandatoryPlies}
            onChange={(value) => setMandatoryPlies(typeof value === "number" ? value : 0)}
          />
          <Tooltip label={t("OpeningTraining.StrictTopMoveHint")} openDelay={250} position="bottom">
            <div style={{ paddingBottom: 6 }}>
              <Checkbox
                size="sm"
                label={t("OpeningTraining.StrictTopMove")}
                checked={strictTopMove}
                onChange={(e) => setStrictTopMove(e.currentTarget.checked)}
              />
            </div>
          </Tooltip>
        </Group>

        {/* Spacious split panel: searchable opening list left, live board preview right */}
        <Group align="stretch" gap="lg" wrap="nowrap">
          <Stack gap="xs" style={{ flex: 1, minWidth: 0 }}>
            <TextInput
              size="sm"
              leftSection={<IconSearch size={15} />}
              placeholder={t("OpeningTraining.SearchPlaceholder", { total: detailed ? 150 : 39 })}
              value={query}
              onChange={(e) => setQuery(e.currentTarget.value)}
            />
            <div
              style={{
                flex: 1,
                minHeight: 332,
                border: "1px solid var(--ui-border)",
                borderRadius: 8,
                background: "var(--ui-surface)",
                overflow: "hidden",
              }}
            >
              <ScrollArea h={332} offsetScrollbars scrollbarSize={7}>
                <Stack gap={2} p={6}>
                  {filtered.map((item) => {
                    const isSelected = selected?.id === item.id;
                    return (
                      <UnstyledButton
                        key={item.id}
                        onClick={() => setSelectedId(item.id)}
                        onDoubleClick={handleConfirm}
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 10,
                          width: "100%",
                          padding: "8px 12px",
                          borderRadius: 6,
                          fontSize: 13.5,
                          fontWeight: isSelected ? 600 : 400,
                          background: isSelected ? "var(--ui-accent)" : "transparent",
                          color: isSelected ? "#ffffff" : "var(--ui-ink)",
                        }}
                      >
                        <span
                          style={{
                            minWidth: 0,
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                        >
                          {decodeHtmlEntities(detailed ? item.displayName : item.family)}
                        </span>
                        <span
                          style={{
                            fontSize: 11.5,
                            opacity: isSelected ? 0.92 : 0.62,
                            flex: "none",
                            fontFamily: "var(--ui-mono)",
                          }}
                        >
                          {item.eco}
                        </span>
                      </UnstyledButton>
                    );
                  })}
                  {filtered.length === 0 && (
                    <Text size="sm" c="dimmed" ta="center" py="xl">
                      {t("OpeningTraining.NoMatches")}
                    </Text>
                  )}
                </Stack>
              </ScrollArea>
            </div>
          </Stack>

          <Stack gap="sm" w={272} style={{ flex: "none" }}>
            {selected && (
              <>
                <div
                  style={{
                    width: 272,
                    height: 272,
                    borderRadius: 6,
                    overflow: "hidden",
                    border: "1px solid var(--ui-border)",
                    boxShadow: "var(--ui-shadow-board)",
                    background: "var(--ui-surface)",
                    // 3D piece sprites stand above the board; anchor at the bottom so they fit.
                    display: "flex",
                    alignItems: "flex-end",
                  }}
                >
                  <Chessground
                    fen={fen}
                    orientation={changeSides ? "black" : "white"}
                    viewOnly
                    coordinates={false}
                    animation={{ enabled: false }}
                  />
                </div>
                <div
                  style={{
                    border: "1px solid var(--ui-border)",
                    borderRadius: 8,
                    background: "var(--ui-surface-subtle)",
                    padding: "10px 12px",
                    minHeight: 88,
                  }}
                >
                  <Group justify="space-between" mb={6} wrap="nowrap" gap="xs">
                    <Text size="sm" fw={700} truncate>
                      {decodeHtmlEntities(selected.family)}
                    </Text>
                    <Badge size="sm" variant="light" style={{ flex: "none" }}>
                      {selected.eco}
                    </Badge>
                  </Group>
                  {selected.variation && (
                    <Text size="xs" c="dimmed" mb={4} truncate>
                      {decodeHtmlEntities(selected.variation)}
                    </Text>
                  )}
                  <Text
                    size="xs"
                    ff="monospace"
                    style={{ lineHeight: 1.45, color: "var(--ui-ink)" }}
                  >
                    {selected.pgn}
                  </Text>
                </div>
              </>
            )}
          </Stack>
        </Group>

        <Group justify="flex-end" gap="sm" pt={4}>
          <Button variant="default" size="sm" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
          <Button size="sm" px="lg" onClick={handleConfirm} disabled={!selected}>
            {t("OpeningTraining.OK")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
