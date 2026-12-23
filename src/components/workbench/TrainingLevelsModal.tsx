import {
  Alert,
  Button,
  Checkbox,
  Divider,
  Group,
  Modal,
  Paper,
  SegmentedControl,
  Select,
  Slider,
  Stack,
  Text,
} from "@mantine/core";
import { useAtom, useAtomValue } from "jotai";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {} from "@tabler/icons-react";
import { enginesAtom, flipBoardAfterMoveAtom } from "@/state/atoms";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import type { LocalEngine } from "@/utils/engines";
import { type VariantKey, VARIANT_SUMMARY_KEYS, variantInfo, VARIANTS } from "@/utils/variants";

export type TrainingLevelMode = "sparring" | "friend" | "fun" | "handicap";
export type TrainingSide = "white" | "black" | "random";
export type TrainingOpponentType = "engine" | "human";

interface MaterialHandicapOption {
  value: string;
  label: string;
  group: string;
  /** Squares removed from Black's starting side; automatically mirrored for White */
  blackSquares: string[];
}

const MATERIAL_HANDICAPS: MaterialHandicapOption[] = [
  { value: "none", label: "No material handicap", group: "Standard", blackSquares: [] },
  { value: "pawn-f", label: "Pawn odds (f-pawn)", group: "Pawn Odds", blackSquares: ["f7"] },
  {
    value: "pawns-fg",
    label: "Two pawns (f + g)",
    group: "Pawn Odds",
    blackSquares: ["f7", "g7"],
  },
  {
    value: "pawns-ah",
    label: "Wing pawns (a + h)",
    group: "Pawn Odds",
    blackSquares: ["a7", "h7"],
  },
  {
    value: "no-pawns",
    label: "No pawns",
    group: "Pawn Odds",
    blackSquares: ["a7", "b7", "c7", "d7", "e7", "f7", "g7", "h7"],
  },
  {
    value: "knight-b",
    label: "Knight odds (b-file)",
    group: "Minor Piece Odds",
    blackSquares: ["b8"],
  },
  {
    value: "knight-g",
    label: "Knight odds (g-file)",
    group: "Minor Piece Odds",
    blackSquares: ["g8"],
  },
  {
    value: "bishop-c",
    label: "Bishop odds (c-file)",
    group: "Minor Piece Odds",
    blackSquares: ["c8"],
  },
  {
    value: "bishop-f",
    label: "Bishop odds (f-file)",
    group: "Minor Piece Odds",
    blackSquares: ["f8"],
  },
  {
    value: "two-knights",
    label: "Two knights (b + g)",
    group: "Minor Piece Odds",
    blackSquares: ["b8", "g8"],
  },
  {
    value: "no-minors",
    label: "No minor pieces",
    group: "Minor Piece Odds",
    blackSquares: ["b8", "c8", "f8", "g8"],
  },
  {
    value: "rook-a",
    label: "Rook odds (a-file)",
    group: "Major Piece Odds",
    blackSquares: ["a8"],
  },
  {
    value: "rook-h",
    label: "Rook odds (h-file)",
    group: "Major Piece Odds",
    blackSquares: ["h8"],
  },
  {
    value: "rook-pawn",
    label: "Rook + pawn (a + f)",
    group: "Major Piece Odds",
    blackSquares: ["a8", "f7"],
  },
  {
    value: "rook-knight",
    label: "Rook + knight (a + b)",
    group: "Major Piece Odds",
    blackSquares: ["a8", "b8"],
  },
  {
    value: "two-rooks",
    label: "Two rooks (a + h)",
    group: "Major Piece Odds",
    blackSquares: ["a8", "h8"],
  },
  { value: "queen", label: "Queen odds (d-file)", group: "Major Piece Odds", blackSquares: ["d8"] },
  {
    value: "queen-rook",
    label: "Queen + rook (d + a)",
    group: "Major Piece Odds",
    blackSquares: ["d8", "a8"],
  },
];

function toWhiteSquare(blackSq: string): string {
  const file = blackSq[0];
  const rank = blackSq[1];
  if (rank === "8") return `${file}1`;
  if (rank === "7") return `${file}2`;
  return blackSq;
}

function buildCombinedHandicapFen(whiteOdds: string, blackOdds: string): string | undefined {
  if (whiteOdds === "none" && blackOdds === "none") return undefined;

  const whiteOpt = MATERIAL_HANDICAPS.find((o) => o.value === whiteOdds);
  const blackOpt = MATERIAL_HANDICAPS.find((o) => o.value === blackOdds);

  const removed = new Set<string>([
    ...(whiteOpt?.blackSquares.map(toWhiteSquare) ?? []),
    ...(blackOpt?.blackSquares ?? []),
  ]);

  const initialRanks = [
    ["r", "n", "b", "q", "k", "b", "n", "r"], // rank 8
    ["p", "p", "p", "p", "p", "p", "p", "p"], // rank 7
    ["", "", "", "", "", "", "", ""], // rank 6
    ["", "", "", "", "", "", "", ""], // rank 5
    ["", "", "", "", "", "", "", ""], // rank 4
    ["", "", "", "", "", "", "", ""], // rank 3
    ["P", "P", "P", "P", "P", "P", "P", "P"], // rank 2
    ["R", "N", "B", "Q", "K", "B", "N", "R"], // rank 1
  ];

  const files = "abcdefgh";
  const fenRanks = initialRanks.map((rank, rIdx) => {
    const rankNum = 8 - rIdx;
    let empty = 0;
    let out = "";
    for (let fIdx = 0; fIdx < 8; fIdx++) {
      const sq = `${files[fIdx]}${rankNum}`;
      const piece = removed.has(sq) ? "" : rank[fIdx];
      if (!piece) {
        empty += 1;
      } else {
        if (empty > 0) {
          out += String(empty);
          empty = 0;
        }
        out += piece;
      }
    }
    if (empty > 0) out += String(empty);
    return out;
  });

  const castling =
    [
      !removed.has("h1") ? "K" : "",
      !removed.has("a1") ? "Q" : "",
      !removed.has("h8") ? "k" : "",
      !removed.has("a8") ? "q" : "",
    ].join("") || "-";

  return `${fenRanks.join("/")} w ${castling} - 0 1`;
}

const MODE_LABELS: Record<TrainingLevelMode, { title: string; desc: string }> = {
  sparring: {
    title: "Sparring",
    desc: "Fixed target strength opponent designed for practical, instructive training games.",
  },
  friend: {
    title: "Friend Mode",
    desc: "Adaptive opponent whose playing strength scales smoothly around your selected Elo target.",
  },
  fun: {
    title: "Handicap & Fun",
    desc: "Configure reduced engine strength and depth cap for a fun opponent.",
  },
  handicap: {
    title: "Handicap Position",
    desc: "Start from a material-odds position with the chosen pieces removed.",
  },
};

const MODE_KEYS: Record<TrainingLevelMode, { title: string; desc: string }> = {
  sparring: { title: "Training.Sparring", desc: "Training.SparringDesc" },
  friend: { title: "Training.FriendMode", desc: "Training.FriendModeDesc" },
  fun: { title: "Training.HandicapFun", desc: "Training.HandicapFunDesc" },
  handicap: {
    title: "Training.HandicapPosition",
    desc: "Training.HandicapPositionDesc",
  },
};

const HANDICAP_KEYS: Record<string, string> = {
  none: "Training.HandicapNone",
  "pawn-f": "Training.HandicapPawnF",
  "pawns-fg": "Training.HandicapPawnsFg",
  "pawns-ah": "Training.HandicapPawnsAh",
  "no-pawns": "Training.HandicapNoPawns",
  "knight-b": "Training.HandicapKnightB",
  "knight-g": "Training.HandicapKnightG",
  "bishop-c": "Training.HandicapBishopC",
  "bishop-f": "Training.HandicapBishopF",
  "two-knights": "Training.HandicapTwoKnights",
  "no-minors": "Training.HandicapNoMinors",
  "rook-a": "Training.HandicapRookA",
  "rook-h": "Training.HandicapRookH",
  "rook-pawn": "Training.HandicapRookPawn",
  "rook-knight": "Training.HandicapRookKnight",
  "two-rooks": "Training.HandicapTwoRooks",
  queen: "Training.HandicapQueen",
  "queen-rook": "Training.HandicapQueenRook",
};

const HANDICAP_GROUP_KEYS: Record<string, string> = {
  Standard: "Training.HandicapGroupStandard",
  "Pawn Odds": "Training.HandicapGroupPawn",
  "Minor Piece Odds": "Training.HandicapGroupMinor",
  "Major Piece Odds": "Training.HandicapGroupMajor",
};

export function TrainingLevelsModal({
  opened,
  initialMode = "sparring",
  onClose,
  onStart,
}: {
  opened: boolean;
  initialMode?: TrainingLevelMode;
  onClose: () => void;
  onStart: (opts: {
    mode: TrainingLevelMode;
    elo: number;
    depth: number;
    oddsFen?: string;
    label: string;
    side: TrainingSide;
    opponentType: TrainingOpponentType;
    engine: LocalEngine | null;
    variant: VariantKey;
  }) => void;
  onOpenRatedGame?: () => void;
  onOpenTactics?: () => void;
  onOpenEndgames?: () => void;
  onOpenOpenings?: () => void;
  onOpenThemeBlitz?: () => void;
  onOpenTestSuite?: () => void;
  onOpenCalculation?: () => void;
}) {
  const { t } = useTranslation();
  const dialogOpen = opened;
  const engines = useAtomValue(enginesAtom);
  const [flipBoardAfterMove, setFlipBoardAfterMove] = useAtom(flipBoardAfterMoveAtom);
  const localEngines = useMemo(
    () => (engines ?? []).filter((e): e is LocalEngine => e.type === "local"),
    [engines],
  );
  const [mode, setMode] = useState<TrainingLevelMode>(initialMode);
  const [elo, setElo] = useState(1400);
  const [depth, setDepth] = useState(4);
  const [whiteHandicap, setWhiteHandicap] = useState<string>("none");
  const [blackHandicap, setBlackHandicap] = useState<string>("none");
  const [side, setSide] = useState<TrainingSide>("white");
  const [opponentType, setOpponentType] = useState<TrainingOpponentType>("engine");
  const [engineId, setEngineId] = useState<string | null>(null);
  const [variant, setVariant] = useState<VariantKey>("standard");
  const [variantSupport, setVariantSupport] = useState<boolean | null>(null);

  const closeDialog = () => {
    onClose();
  };

  useEffect(() => {
    setMode(initialMode);
  }, [initialMode, dialogOpen]);

  useEffect(() => {
    if (!dialogOpen) return;
    if (engineId && localEngines.some((e) => e.id === engineId)) return;
    const preferred = localEngines.find((e) => e.loaded) ?? localEngines[0] ?? null;
    setEngineId(preferred?.id ?? null);
  }, [dialogOpen, engineId, localEngines]);

  const selectedEngine = localEngines.find((e) => e.id === engineId) ?? null;

  const variantNeedsEngine = variantInfo(variant).engine === "variant";
  // Ask the engine itself (its advertised UCI_Variant list), so engines added
  // through the GUI work without any hardcoded per-engine table.
  useEffect(() => {
    const engine = localEngines.find((e) => e.id === engineId) ?? null;
    if (!dialogOpen || opponentType !== "engine" || !engine || !variantNeedsEngine) {
      setVariantSupport(null);
      return;
    }
    let cancelled = false;
    setVariantSupport(null);
    void engineCanPlayVariant(engine, variant).then((supported) => {
      if (!cancelled) setVariantSupport(supported);
    });
    return () => {
      cancelled = true;
    };
  }, [dialogOpen, opponentType, engineId, variant, variantNeedsEngine, localEngines]);

  const variantChecking =
    variantNeedsEngine && opponentType === "engine" && !!selectedEngine && variantSupport === null;
  const variantUnsupported =
    variantNeedsEngine && opponentType === "engine" && !!selectedEngine && variantSupport === false;

  const whiteHandicapOption =
    MATERIAL_HANDICAPS.find((p) => p.value === whiteHandicap) ?? MATERIAL_HANDICAPS[0];
  const blackHandicapOption =
    MATERIAL_HANDICAPS.find((p) => p.value === blackHandicap) ?? MATERIAL_HANDICAPS[0];

  const groupedSelectData = useMemo(
    () =>
      Object.entries(HANDICAP_GROUP_KEYS).map(([group, key]) => ({
        group: t(key),
        items: MATERIAL_HANDICAPS.filter((p) => p.group === group).map((p) => ({
          value: p.value,
          label: t(HANDICAP_KEYS[p.value] ?? p.label),
        })),
      })),
    [t],
  );

  const info = MODE_LABELS[mode];
  const engineSupportsElo = (selectedEngine?.settings ?? []).some((s) => s.name === "UCI_Elo");

  const eloControl = (
    <Stack gap={6}>
      <Group justify="space-between" align="baseline">
        <Text size="xs" fw={600}>
          {t("Training.TargetStrength")}
        </Text>
        <Text size="xs" fw={700} ff="monospace">
          {t("Training.EloValue", { elo })}
        </Text>
      </Group>
      <Slider
        size="sm"
        min={800}
        max={2600}
        step={50}
        value={elo}
        onChange={setElo}
        marks={[
          { value: 800, label: "800" },
          { value: 1400, label: "1400" },
          { value: 2000, label: "2000" },
          { value: 2600, label: "2600" },
        ]}
        styles={{ markLabel: { fontSize: 10, fontFamily: "var(--ui-mono)" } }}
      />
    </Stack>
  );

  const depthControl = (
    <Stack gap={6}>
      <Group justify="space-between" align="baseline">
        <Text size="xs" fw={600}>
          {t("Training.SearchDepthCap")}
        </Text>
        <Text size="xs" fw={700} ff="monospace">
          {t("Training.DepthValue", { depth })}
        </Text>
      </Group>
      <Slider size="sm" min={1} max={14} step={1} value={depth} onChange={setDepth} />
    </Stack>
  );

  const resolvedOddsFen =
    mode === "handicap" && variant === "standard"
      ? buildCombinedHandicapFen(whiteHandicap, blackHandicap)
      : undefined;

  const hasAnyHandicap = whiteHandicap !== "none" || blackHandicap !== "none";
  const handicapSummary =
    whiteHandicap === "none" && blackHandicap === "none"
      ? t("Training.EqualPosition")
      : [
          whiteHandicap !== "none"
            ? t("Training.WhiteDrops", {
                piece: t(HANDICAP_KEYS[whiteHandicapOption.value] ?? whiteHandicapOption.label),
              })
            : null,
          blackHandicap !== "none"
            ? t("Training.BlackDrops", {
                piece: t(HANDICAP_KEYS[blackHandicapOption.value] ?? blackHandicapOption.label),
              })
            : null,
        ]
          .filter(Boolean)
          .join(" · ");

  return (
    <>
      <Modal
        opened={dialogOpen}
        onClose={closeDialog}
        title={
          <Text fw={600} size="sm" lts={0.2}>
            {t("Training.LevelsTitle")}
          </Text>
        }
        size={500}
        radius="xs"
        centered
        padding="md"
      >
        <Stack gap="sm">
          <SegmentedControl
            fullWidth
            size="xs"
            radius="xs"
            value={mode}
            onChange={(v) => setMode(v as TrainingLevelMode)}
            data={[
              { label: t("Training.Sparring"), value: "sparring" },
              { label: t("Training.FriendMode"), value: "friend" },
              { label: t("Training.HandicapFun"), value: "fun" },
              { label: t("Training.HandicapPosition"), value: "handicap" },
            ]}
          />

          <Text size="xs" c="dimmed" lh={1.45}>
            {t(MODE_KEYS[mode].desc)}
          </Text>

          <Paper withBorder radius="xs" p="sm" style={{ background: "var(--ui-surface-subtle)" }}>
            <Stack gap="md">
              <Stack gap={4}>
                <Select
                  label={t("Training.Variant")}
                  size="xs"
                  radius="xs"
                  data={VARIANTS.map((v) => ({ value: v.key, label: v.label }))}
                  value={variant}
                  onChange={(value) => setVariant((value as VariantKey | null) ?? "standard")}
                  allowDeselect={false}
                />
                <Text size="11px" c="dimmed">
                  {t(VARIANT_SUMMARY_KEYS[variant])}
                </Text>
              </Stack>
              <Group grow align="flex-end" gap="sm">
                <Stack gap={4}>
                  <Text size="xs" fw={600}>
                    {t("Training.PlayAs")}
                  </Text>
                  <SegmentedControl
                    fullWidth
                    size="xs"
                    radius="xs"
                    value={side}
                    onChange={(v) => setSide(v as TrainingSide)}
                    data={[
                      { label: t("Fen.White"), value: "white" },
                      { label: t("Fen.Black"), value: "black" },
                      { label: t("Training.Random"), value: "random" },
                    ]}
                  />
                </Stack>
                <Stack gap={4}>
                  <Text size="xs" fw={600}>
                    {t("Training.Opponent")}
                  </Text>
                  <SegmentedControl
                    fullWidth
                    size="xs"
                    radius="xs"
                    value={opponentType}
                    onChange={(v) => setOpponentType(v as TrainingOpponentType)}
                    data={[
                      { label: t("Training.Engine"), value: "engine" },
                      { label: t("Training.Human"), value: "human" },
                    ]}
                  />
                </Stack>
              </Group>

              {opponentType === "engine" ? (
                <>
                  <Select
                    label={t("Training.OpponentEngine")}
                    placeholder={
                      localEngines.length > 0
                        ? t("Training.SelectEngine")
                        : t("Training.NoLocalEngine")
                    }
                    size="xs"
                    radius="xs"
                    disabled={localEngines.length === 0}
                    data={localEngines.map((e) => ({ value: e.id, label: e.name }))}
                    value={engineId}
                    onChange={setEngineId}
                    nothingFoundMessage={t("Training.NoEnginesFound")}
                  />

                  {localEngines.length === 0 && (
                    <Text size="11px" c="dimmed" mt={-6}>
                      {t("Training.NoEngineHint")}
                    </Text>
                  )}

                  {variantChecking && (
                    <Text size="11px" c="dimmed" mt={-6}>
                      {t("Training.CheckingVariantSupport", {
                        engine: selectedEngine?.name,
                        variant: variantInfo(variant).label,
                      })}
                    </Text>
                  )}

                  {variantUnsupported && (
                    <Alert
                      color="red"
                      variant="light"
                      title={t("Training.VariantUnsupported")}
                      p="xs"
                    >
                      <Text size="xs">
                        {t("Training.VariantUnsupportedPick", {
                          engine: selectedEngine?.name ?? t("Training.SelectedEngine"),
                          variant: variantInfo(variant).label,
                        })}
                      </Text>
                    </Alert>
                  )}

                  <Divider color="var(--ui-border-subtle)" />

                  {!engineSupportsElo && selectedEngine && (
                    <Text size="11px" c="dimmed">
                      {t("Training.NoEloDepthPrimary")}
                    </Text>
                  )}

                  {engineSupportsElo ? (
                    <>
                      {eloControl}
                      <Divider color="var(--ui-border-subtle)" mt={4} />
                      {depthControl}
                    </>
                  ) : (
                    <>
                      {depthControl}
                      <Divider color="var(--ui-border-subtle)" mt={4} />
                      {eloControl}
                    </>
                  )}
                </>
              ) : (
                <Checkbox
                  size="xs"
                  label={t("Training.FlipAfterEachTurn")}
                  checked={flipBoardAfterMove}
                  onChange={(event) => setFlipBoardAfterMove(event.currentTarget.checked)}
                />
              )}

              {mode === "handicap" && variant !== "standard" && (
                <Text size="11px" c="dimmed">
                  {t("Training.MaterialStandardOnly")}
                </Text>
              )}

              {mode === "handicap" && variant === "standard" && (
                <>
                  <Divider color="var(--ui-border-subtle)" />
                  <Stack gap={6}>
                    <Group grow align="flex-start" gap="sm">
                      <Select
                        label={t("Training.MaterialHandicapWhite")}
                        size="xs"
                        radius="xs"
                        searchable
                        data={groupedSelectData}
                        value={whiteHandicap}
                        onChange={(v) => setWhiteHandicap(v ?? "none")}
                      />
                      <Select
                        label={t("Training.MaterialHandicapBlack")}
                        size="xs"
                        radius="xs"
                        searchable
                        data={groupedSelectData}
                        value={blackHandicap}
                        onChange={(v) => setBlackHandicap(v ?? "none")}
                      />
                    </Group>
                    <Text size="11px" c="dimmed">
                      {handicapSummary}
                    </Text>
                  </Stack>
                </>
              )}
            </Stack>
          </Paper>

          <Group justify="flex-end" gap="xs" pt={4}>
            <Button variant="default" size="xs" radius="xs" onClick={closeDialog}>
              {t("Common.Cancel")}
            </Button>
            <Button
              size="xs"
              radius="xs"
              disabled={variantChecking || variantUnsupported}
              onClick={() => {
                const strengthSuffix = opponentType === "engine" ? ` (${elo})` : " (Human)";
                onStart({
                  mode,
                  elo,
                  depth,
                  oddsFen: resolvedOddsFen,
                  side,
                  opponentType,
                  engine: opponentType === "engine" ? selectedEngine : null,
                  variant,
                  label:
                    mode === "handicap" && variant === "standard" && hasAnyHandicap
                      ? `${info.title}: W(${whiteHandicapOption.label}) / B(${blackHandicapOption.label})${strengthSuffix}`
                      : `${info.title}${variant === "standard" ? "" : ` (${variantInfo(variant).shortLabel})`}${strengthSuffix}`,
                });
                closeDialog();
              }}
            >
              {t("Training.StartGame")}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}
