import type { Rules } from "chessops";
import { makeFen } from "chessops/fen";
import { defaultPosition } from "chessops/variant";
import { generateChess960Fen } from "./chess960";

export type VariantKey =
  | "standard"
  | "chess960"
  | "antichess"
  | "atomic"
  | "crazyhouse"
  | "horde"
  | "kingOfTheHill"
  | "racingKings"
  | "threeCheck";

export interface VariantInfo {
  key: VariantKey;
  /** Lichess-style display name. */
  label: string;
  shortLabel: string;
  rules: Rules;
  startFen: () => string;
  /** "any" means a normal UCI engine is enough; "variant" needs Fairy-Stockfish. */
  engine: "any" | "variant";
  summary: string;
}

const startFen = (rules: Rules) => () => makeFen(defaultPosition(rules).toSetup());

export const VARIANTS: VariantInfo[] = [
  {
    key: "standard",
    label: "Standard",
    shortLabel: "Standard",
    rules: "chess",
    startFen: startFen("chess"),
    engine: "any",
    summary: "Classic chess rules.",
  },
  {
    key: "chess960",
    label: "Chess960",
    shortLabel: "960",
    rules: "chess",
    startFen: generateChess960Fen,
    engine: "any",
    summary: "Randomized back rank with Chess960 castling.",
  },
  {
    key: "antichess",
    label: "Giveaway (Antichess)",
    shortLabel: "Giveaway",
    rules: "antichess",
    startFen: startFen("antichess"),
    engine: "variant",
    summary: "Lose every piece to win; captures are forced and kings are not royal.",
  },
  {
    key: "atomic",
    label: "Atomic",
    shortLabel: "Atomic",
    rules: "atomic",
    startFen: startFen("atomic"),
    engine: "variant",
    summary: "Captures explode, taking every piece on and around the target square.",
  },
  {
    key: "crazyhouse",
    label: "Crazyhouse",
    shortLabel: "Crazyhouse",
    rules: "crazyhouse",
    startFen: startFen("crazyhouse"),
    engine: "variant",
    summary: "Captured pieces switch sides and can be dropped back on the board.",
  },
  {
    key: "horde",
    label: "Horde",
    shortLabel: "Horde",
    rules: "horde",
    startFen: startFen("horde"),
    engine: "variant",
    summary: "A pawn horde faces the regular army; White has no king.",
  },
  {
    key: "kingOfTheHill",
    label: "King of the Hill",
    shortLabel: "KOTH",
    rules: "kingofthehill",
    startFen: startFen("kingofthehill"),
    engine: "variant",
    summary: "Move your king to one of the four center squares to win.",
  },
  {
    key: "racingKings",
    label: "Racing Kings",
    shortLabel: "Racing",
    rules: "racingkings",
    startFen: startFen("racingkings"),
    engine: "variant",
    summary: "Race your king to the eighth rank; there is no check.",
  },
  {
    key: "threeCheck",
    label: "Three-check",
    shortLabel: "3-check",
    rules: "3check",
    startFen: startFen("3check"),
    engine: "variant",
    summary: "Win by giving check three times.",
  },
];

/** Translation keys for the one-line variant summaries; resolved at the render site. */
export const VARIANT_SUMMARY_KEYS: Record<VariantKey, string> = {
  standard: "Variant.Standard.Summary",
  chess960: "Variant.Chess960.Summary",
  antichess: "Variant.Antichess.Summary",
  atomic: "Variant.Atomic.Summary",
  crazyhouse: "Variant.Crazyhouse.Summary",
  horde: "Variant.Horde.Summary",
  kingOfTheHill: "Variant.KingOfTheHill.Summary",
  racingKings: "Variant.RacingKings.Summary",
  threeCheck: "Variant.ThreeCheck.Summary",
};

const normalize = (name?: string | null) =>
  (name ?? "").trim().toLowerCase().replace(/[\s_-]+/g, "");

/** Maps Lichess names, UCI names and aliases to a chessops ruleset. */
export function rulesFromVariant(name?: string | null): Rules {
  switch (normalize(name)) {
    case "antichess":
    case "giveaway":
    case "giveawaychess":
    case "giveaway(antichess)":
    case "suicide":
      return "antichess";
    case "atomic":
      return "atomic";
    case "crazyhouse":
      return "crazyhouse";
    case "horde":
      return "horde";
    case "kingofthehill":
      return "kingofthehill";
    case "racingkings":
      return "racingkings";
    case "threecheck":
    case "3check":
      return "3check";
    default:
      return "chess";
  }
}

export function variantInfo(name?: string | null): VariantInfo {
  if (normalize(name) === "chess960") {
    return VARIANTS.find((v) => v.key === "chess960")!;
  }
  const rules = rulesFromVariant(name);
  return VARIANTS.find((v) => v.rules === rules) ?? VARIANTS[0];
}

export function variantKey(name?: string | null): VariantKey {
  return variantInfo(name).key;
}

export function startFenForVariant(name?: string | null): string {
  return variantInfo(name).startFen();
}

export function isVariantEngineRequired(name?: string | null): boolean {
  return variantInfo(name).engine === "variant";
}

/** Header tag value understood by the PGN parser and the Rust backend. */
export function headerName(info: VariantInfo): string {
  if (info.key === "standard") return "Standard";
  if (info.key === "chess960") return "Chess960";
  if (info.key === "antichess") return "Antichess";
  return info.label;
}
