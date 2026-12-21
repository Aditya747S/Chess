import { headerName, type VariantKey, variantInfo } from "./variants";

export type DownloadSpeed =
  | "ultraBullet"
  | "bullet"
  | "blitz"
  | "rapid"
  | "classical"
  | "correspondence";

/** What the user chose to download from an account. */
export interface DownloadOptions {
  variants: VariantKey[];
  speeds: DownloadSpeed[];
  rated: boolean;
  casual: boolean;
  /** Epoch milliseconds, inclusive. */
  since: number | null;
  /** Epoch milliseconds, inclusive. */
  until: number | null;
}

export const DOWNLOAD_SPEEDS: DownloadSpeed[] = [
  "ultraBullet",
  "bullet",
  "blitz",
  "rapid",
  "classical",
  "correspondence",
];

const LICHESS_PERF_BY_SPEED: Record<DownloadSpeed, string> = {
  ultraBullet: "ultraBullet",
  bullet: "bullet",
  blitz: "blitz",
  rapid: "rapid",
  classical: "classical",
  correspondence: "correspondence",
};

const LICHESS_PERF_BY_VARIANT: Partial<Record<VariantKey, string>> = {
  chess960: "chess960",
  antichess: "antichess",
  atomic: "atomic",
  crazyhouse: "crazyhouse",
  horde: "horde",
  kingOfTheHill: "kingOfTheHill",
  racingKings: "racingKings",
  threeCheck: "threeCheck",
};

/** Lichess perf types for the selected variants and speeds. */
export function lichessPerfTypes(options: Pick<DownloadOptions, "variants" | "speeds">): string[] {
  const perfs = new Set<string>();
  for (const variant of options.variants) {
    if (variant === "standard") {
      for (const speed of options.speeds) perfs.add(LICHESS_PERF_BY_SPEED[speed]);
    } else {
      const perf = LICHESS_PERF_BY_VARIANT[variant];
      if (perf) perfs.add(perf);
    }
  }
  return [...perfs];
}

export function buildLichessDownloadUrl(
  baseURL: string,
  player: string,
  options: DownloadOptions,
): string {
  const params = new URLSearchParams();
  const perfs = lichessPerfTypes(options);
  if (perfs.length > 0) params.set("perfType", perfs.join(","));
  // Omit `rated` to download both rated and casual games.
  if (options.rated !== options.casual) params.set("rated", String(options.rated));
  if (options.since !== null) params.set("since", String(options.since));
  if (options.until !== null) params.set("until", String(options.until));
  params.set("sort", "dateAsc");
  params.set("clocks", "true");
  return `${baseURL}/games/user/${encodeURIComponent(player)}?${params.toString()}`;
}

const CHESSCOM_RULES_TO_VARIANT: Record<string, VariantKey> = {
  chess: "standard",
  chess960: "chess960",
  crazyhouse: "crazyhouse",
  kingofthehill: "kingOfTheHill",
  threecheck: "threeCheck",
  atomic: "atomic",
  horde: "horde",
};

/** Chess.com rules name to an app variant; null when the app cannot play it. */
export function chessComRulesToVariantKey(rules: string): VariantKey | null {
  return CHESSCOM_RULES_TO_VARIANT[rules.toLowerCase()] ?? null;
}

const CHESSCOM_TIME_CLASS: Record<string, DownloadSpeed> = {
  ultrabullet: "ultraBullet",
  bullet: "bullet",
  blitz: "blitz",
  rapid: "rapid",
  classical: "classical",
  daily: "correspondence",
};

export interface ChessComGameMeta {
  rules: string;
  time_class?: string | null;
  rated: boolean;
  end_time: number;
}

/**
 * Chess.com's PGN does not always carry the variant tag, so write the
 * canonical name from the API's `rules` field. Bughouse (two-board team game)
 * cannot be represented by this app and is dropped.
 */
export function ensureVariantTag(
  pgn: string | null | undefined,
  rules: string,
): string | null {
  if (!pgn) return null;
  if (rules.toLowerCase() === "bughouse") return null;
  const key = chessComRulesToVariantKey(rules);
  if (!key || key === "standard") return pgn;
  const name = headerName(variantInfo(key));
  if (/^\[Variant\s/m.test(pgn)) {
    return pgn.replace(/^\[Variant\s+[^\]]*\]$/m, `[Variant "${name}"]`);
  }
  const headerEnd = /\r?\n\r?\n/.exec(pgn);
  if (!headerEnd) return pgn;
  const separator = headerEnd[0].startsWith("\r\n") ? "\r\n" : "\n";
  return `${pgn.slice(0, headerEnd.index)}${separator}[Variant "${name}"]${pgn.slice(headerEnd.index)}`;
}

export function chessComGameMatches(game: ChessComGameMeta, options: DownloadOptions): boolean {
  if (game.rated && !options.rated) return false;
  if (!game.rated && !options.casual) return false;

  const variant = chessComRulesToVariantKey(game.rules);
  if (!variant || !options.variants.includes(variant)) return false;

  // Time control narrows standard games; Lichess cannot filter variants by
  // speed either, so variant games are included at every speed.
  if (variant === "standard") {
    const speed = CHESSCOM_TIME_CLASS[(game.time_class ?? "").toLowerCase()];
    if (speed && !options.speeds.includes(speed)) return false;
  }

  const playedAt = game.end_time * 1000;
  if (options.since !== null && playedAt < options.since) return false;
  if (options.until !== null && playedAt > options.until) return false;
  return true;
}

export function isDownloadOptionsValid(options: DownloadOptions): boolean {
  if (!options.rated && !options.casual) return false;
  if (options.variants.length === 0) return false;
  if (options.variants.includes("standard") && options.speeds.length === 0) return false;
  if (options.since !== null && options.until !== null && options.since > options.until) {
    return false;
  }
  return true;
}
