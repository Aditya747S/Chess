import type { Color } from "chessops";
import type { NormalizedGame, ScoreValue } from "@/bindings";
import { getAccuracy, getCPLoss, getWinChance, INITIAL_SCORE, normalizeScore } from "@/utils/score";

export interface MoveQualityCounts {
  brilliant: number;
  good: number;
  interesting: number;
  inaccuracy: number;
  mistake: number;
  blunder: number;
}

export type MoveQualityKey = keyof MoveQualityCounts;

export interface PhaseAccuracy {
  accuracy: number | null;
  acpl: number | null;
  moveCount: number;
}

export interface GamePhaseAccuracy {
  opening: PhaseAccuracy;
  middlegame: PhaseAccuracy;
  endgame: PhaseAccuracy;
}

export interface GameAccuracySummary {
  whiteAccuracy: number | null;
  blackAccuracy: number | null;
  whiteAcpl: number | null;
  blackAcpl: number | null;
  evalCount: number;
  whiteCounts: MoveQualityCounts;
  blackCounts: MoveQualityCounts;
  whitePhases: GamePhaseAccuracy;
  blackPhases: GamePhaseAccuracy;
}

export interface OpeningPerformance {
  key: string;
  eco: string | null;
  name: string | null;
  games: number;
  wins: number;
  draws: number;
  losses: number;
  scorePct: number;
  analyzedGames: number;
  avgAccuracy: number | null;
}

export interface PlayerInsights {
  player: string;
  games: number;
  wins: number;
  draws: number;
  losses: number;
  scorePct: number;
  analyzedGames: number;
  gameTrend: {
    index: number;
    date: string;
    opponent: string;
    color: "W" | "B";
    accuracy: number;
    acpl: number;
  }[];
  whiteGames: number;
  blackGames: number;
  whiteAnalyzedGames: number;
  blackAnalyzedGames: number;
  avgAccuracy: number | null;
  whiteAccuracy: number | null;
  blackAccuracy: number | null;
  avgAcpl: number | null;
  whiteAcpl: number | null;
  blackAcpl: number | null;
  moveCounts: MoveQualityCounts;
  phases: GamePhaseAccuracy;
  openings: OpeningPerformance[];
  bestOpenings: OpeningPerformance[];
  worstOpenings: OpeningPerformance[];
  strengths: string[];
  weaknesses: string[];
}

export interface DetectedAccount {
  player: string;
  platform: "lichess" | "chesscom";
}

interface ParsedPly {
  ply: number;
  color: Color;
  evalAfter: ScoreValue | null;
  quality: MoveQualityKey | null;
}

interface PhaseAccumulator {
  accuracySum: number;
  acplSum: number;
  count: number;
}

function emptyCounts(): MoveQualityCounts {
  return {
    brilliant: 0,
    good: 0,
    interesting: 0,
    inaccuracy: 0,
    mistake: 0,
    blunder: 0,
  };
}

function emptyPhaseAccumulators(): Record<keyof GamePhaseAccuracy, PhaseAccumulator> {
  return {
    opening: { accuracySum: 0, acplSum: 0, count: 0 },
    middlegame: { accuracySum: 0, acplSum: 0, count: 0 },
    endgame: { accuracySum: 0, acplSum: 0, count: 0 },
  };
}

function finalizePhase(acc: PhaseAccumulator): PhaseAccuracy {
  if (acc.count === 0) {
    return { accuracy: null, acpl: null, moveCount: 0 };
  }
  return {
    accuracy: round1(acc.accuracySum / acc.count),
    acpl: round1(acc.acplSum / acc.count),
    moveCount: acc.count,
  };
}

function round1(value: number): number {
  return Math.round(value * 10) / 10;
}

function nagToQuality(token: string): MoveQualityKey | null {
  switch (token) {
    case "$3":
    case "!!":
      return "brilliant";
    case "$1":
    case "!":
      return "good";
    case "$5":
    case "!?":
      return "interesting";
    case "$6":
    case "?!":
      return "inaccuracy";
    case "$2":
    case "?":
      return "mistake";
    case "$4":
    case "??":
      return "blunder";
    default:
      return null;
  }
}

function parseEvalTag(comment: string): ScoreValue | null {
  const match = comment.match(/\[%eval\s+([^\s\]}]+)/i);
  if (!match) return null;
  const raw = match[1].trim().split(",")[0];
  if (!raw) return null;

  const mateMatch = raw.match(/^([+-]?)(?:#|M)([+-]?\d+)$/i);
  if (mateMatch) {
    const signPrefix = mateMatch[1] === "-" ? -1 : 1;
    const value = Number.parseInt(mateMatch[2], 10);
    if (!Number.isFinite(value)) return null;
    if (value === 0) return { type: "mate", value: 0 };
    return { type: "mate", value: value < 0 ? value : value * signPrefix };
  }

  const pawns = Number.parseFloat(raw);
  if (!Number.isFinite(pawns)) return null;
  return { type: "cp", value: Math.round(pawns * 100) };
}

function isResultToken(token: string): boolean {
  return token === "1-0" || token === "0-1" || token === "1/2-1/2" || token === "*";
}

function splitSanQuality(token: string): { san: string; quality: MoveQualityKey | null } {
  const match = token.match(/^(.+?)(!!|\?\?|!\?|\?!|!|\?)$/);
  if (!match) return { san: token, quality: null };
  return { san: match[1], quality: nagToQuality(match[2]) };
}

/**
 * Parses mainline plies, [%eval ...] tags, and move-quality NAGs from a PGN moves string.
 * Nested variations (...) and PGN headers [...] are skipped so accuracy reflects only the played game.
 */
export function parseMainlineAnnotations(movesPgn: string): ParsedPly[] {
  if (!movesPgn || movesPgn.trim().length === 0) return [];

  const plies: ParsedPly[] = [];
  let i = 0;
  let variationDepth = 0;
  let nextColor: Color = "white";
  let lastMovePly: ParsedPly | null = null;
  const len = movesPgn.length;

  while (i < len) {
    const ch = movesPgn[i];

    // Skip whitespace
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }

    // Comments {...}
    if (ch === "{") {
      const end = movesPgn.indexOf("}", i + 1);
      const comment = end === -1 ? movesPgn.slice(i + 1) : movesPgn.slice(i + 1, end);
      if (variationDepth === 0 && lastMovePly) {
        const parsedEval = parseEvalTag(comment);
        if (parsedEval) {
          lastMovePly.evalAfter = parsedEval;
        }
      }
      i = end === -1 ? len : end + 1;
      continue;
    }

    // Variations (...)
    if (ch === "(") {
      variationDepth += 1;
      i += 1;
      continue;
    }
    if (ch === ")") {
      variationDepth = Math.max(0, variationDepth - 1);
      i += 1;
      continue;
    }

    if (variationDepth > 0) {
      i += 1;
      continue;
    }

    // Line comments ;...
    if (ch === ";") {
      const end = movesPgn.indexOf("\n", i + 1);
      i = end === -1 ? len : end + 1;
      continue;
    }

    // Header lines [...]
    if (ch === "[") {
      const end = movesPgn.indexOf("]", i + 1);
      i = end === -1 ? len : end + 1;
      continue;
    }

    // Read next token
    let end = i;
    while (end < len && !/[\s{}()[\];]/.test(movesPgn[end])) {
      end += 1;
    }
    const token = movesPgn.slice(i, end);
    i = end;

    if (!token || isResultToken(token)) continue;

    // Move numbers (e.g. 1., 1..., 24.)
    const blackNumMatch = token.match(/^\d+\.\.\.$/);
    if (blackNumMatch) {
      nextColor = "black";
      continue;
    }
    if (/^\d+\.$/.test(token)) {
      nextColor = "white";
      continue;
    }
    // Joined move number + move (e.g. 1.e4 or 1...e5)
    let moveToken = token;
    const joinedBlack = token.match(/^\d+\.\.\.(.+)$/);
    const joinedWhite = token.match(/^\d+\.(.+)$/);
    if (joinedBlack) {
      nextColor = "black";
      moveToken = joinedBlack[1];
    } else if (joinedWhite) {
      nextColor = "white";
      moveToken = joinedWhite[1];
    }

    // Numeric NAG ($1, $2, etc.)
    if (moveToken.startsWith("$")) {
      const quality = nagToQuality(moveToken);
      if (quality && lastMovePly && !lastMovePly.quality) {
        lastMovePly.quality = quality;
      }
      continue;
    }

    if (isResultToken(moveToken) || moveToken === "...") continue;

    const { quality } = splitSanQuality(moveToken);
    const plyObj: ParsedPly = {
      ply: plies.length + 1,
      color: nextColor,
      evalAfter: null,
      quality,
    };
    plies.push(plyObj);
    lastMovePly = plyObj;
    nextColor = nextColor === "white" ? "black" : "white";
  }

  return plies;
}

function resolveMateZero(score: ScoreValue, colorJustMoved: Color): ScoreValue {
  if (score.type === "mate" && score.value === 0) {
    return { type: "mate", value: colorJustMoved === "white" ? 1 : -1 };
  }
  return score;
}

function phaseKeyForPly(ply: number): keyof GamePhaseAccuracy {
  if (ply <= 24) return "opening";
  if (ply <= 60) return "middlegame";
  return "endgame";
}

function classifyByWinChanceDrop(
  prev: ScoreValue,
  next: ScoreValue,
  color: Color,
): MoveQualityKey | null {
  const prevCP = normalizeScore(prev, color);
  const nextCP = normalizeScore(next, color);
  const drop = getWinChance(prevCP) - getWinChance(nextCP);
  if (drop > 20) return "blunder";
  if (drop > 10) return "mistake";
  if (drop > 5) return "inaccuracy";
  return null;
}

/**
 * Computes Lichess-style win-chance accuracy, ACPL, phase breakdown, and move quality counts
 * for both sides using real [%eval ...] tags and NAG annotations stored in `movesPgn`.
 */
export function computeGameAccuracy(movesPgn: string): GameAccuracySummary {
  const plies = parseMainlineAnnotations(movesPgn);
  const whiteCounts = emptyCounts();
  const blackCounts = emptyCounts();
  const whitePhasesAcc = emptyPhaseAccumulators();
  const blackPhasesAcc = emptyPhaseAccumulators();

  let evalCount = 0;
  let whiteAccSum = 0;
  let whiteAcplSum = 0;
  let whiteEvalMoves = 0;
  let blackAccSum = 0;
  let blackAcplSum = 0;
  let blackEvalMoves = 0;

  let prevEval: ScoreValue | null = null;

  for (let idx = 0; idx < plies.length; idx += 1) {
    const ply = plies[idx];
    const counts = ply.color === "white" ? whiteCounts : blackCounts;
    const phaseAcc =
      ply.color === "white"
        ? whitePhasesAcc[phaseKeyForPly(ply.ply)]
        : blackPhasesAcc[phaseKeyForPly(ply.ply)];

    const evalAfter = ply.evalAfter ? resolveMateZero(ply.evalAfter, ply.color) : null;
    if (evalAfter) {
      evalCount += 1;
    }

    const evalBefore = prevEval ?? (idx === 0 && evalAfter ? INITIAL_SCORE.value : null);

    let moveQuality = ply.quality;

    if (evalBefore && evalAfter) {
      const acc = getAccuracy(evalBefore, evalAfter, ply.color);
      const cpLoss = getCPLoss(evalBefore, evalAfter, ply.color);

      if (ply.color === "white") {
        whiteAccSum += acc;
        whiteAcplSum += cpLoss;
        whiteEvalMoves += 1;
      } else {
        blackAccSum += acc;
        blackAcplSum += cpLoss;
        blackEvalMoves += 1;
      }

      phaseAcc.accuracySum += acc;
      phaseAcc.acplSum += cpLoss;
      phaseAcc.count += 1;

      if (!moveQuality) {
        moveQuality = classifyByWinChanceDrop(evalBefore, evalAfter, ply.color);
      }
    }

    if (moveQuality) {
      counts[moveQuality] += 1;
    }

    prevEval = evalAfter;
  }

  return {
    whiteAccuracy: whiteEvalMoves > 0 ? round1(whiteAccSum / whiteEvalMoves) : null,
    blackAccuracy: blackEvalMoves > 0 ? round1(blackAccSum / blackEvalMoves) : null,
    whiteAcpl: whiteEvalMoves > 0 ? round1(whiteAcplSum / whiteEvalMoves) : null,
    blackAcpl: blackEvalMoves > 0 ? round1(blackAcplSum / blackEvalMoves) : null,
    evalCount,
    whiteCounts,
    blackCounts,
    whitePhases: {
      opening: finalizePhase(whitePhasesAcc.opening),
      middlegame: finalizePhase(whitePhasesAcc.middlegame),
      endgame: finalizePhase(whitePhasesAcc.endgame),
    },
    blackPhases: {
      opening: finalizePhase(blackPhasesAcc.opening),
      middlegame: finalizePhase(blackPhasesAcc.middlegame),
      endgame: finalizePhase(blackPhasesAcc.endgame),
    },
  };
}

function getHeaderValue(game: NormalizedGame, keys: string[]): string | null {
  if (game.other) {
    for (const key of keys) {
      const val = game.other[key];
      if (typeof val === "string" && val.trim().length > 0) {
        return val.trim();
      }
    }
  }
  if (game.moves) {
    for (const key of keys) {
      const match = game.moves.match(new RegExp(`\\[${key}\\s+"([^"]+)"\\]`, "i"));
      if (match?.[1]?.trim()) {
        return match[1].trim();
      }
    }
  }
  return null;
}

export function getOpeningLabel(
  game: NormalizedGame,
): { eco: string | null; name: string | null; key: string } | null {
  const eco = getHeaderValue(game, ["ECO", "eco"]);
  const name = getHeaderValue(game, ["Opening", "opening"]);
  if (!eco && !name) return null;
  const key = eco && name ? `${eco}: ${name}` : (name ?? eco ?? "Unknown");
  return { eco, name, key };
}

function countPlayersInGames(games: NormalizedGame[]): Map<string, { display: string; count: number }> {
  const counts = new Map<string, { display: string; count: number }>();
  for (const game of games) {
    for (const raw of [game.white, game.black]) {
      const name = raw?.trim();
      if (!name || name === "?") continue;
      const key = name.toLowerCase();
      const prev = counts.get(key);
      if (prev) {
        prev.count += 1;
      } else {
        counts.set(key, { display: name, count: 1 });
      }
    }
  }
  return counts;
}

export function listPlayersFromGames(games: NormalizedGame[]): { name: string; count: number }[] {
  return Array.from(countPlayersInGames(games).values())
    .map((entry) => ({ name: entry.display, count: entry.count }))
    .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
}

/**
 * Detects whether a database belongs to a Lichess or Chess.com user account
 * from its title/filename and matches the account owner inside the loaded games.
 */
export function detectAccountPlayer(
  dbTitle: string | undefined,
  dbFile: string | undefined,
  games: NormalizedGame[],
): DetectedAccount | null {
  const combined = `${dbTitle ?? ""} ${dbFile ?? ""}`.toLowerCase();
  let platform: "lichess" | "chesscom" | null = null;
  if (combined.includes("lichess")) platform = "lichess";
  else if (combined.includes("chesscom") || combined.includes("chess.com")) platform = "chesscom";
  if (!platform || games.length === 0) return null;

  const baseName = (dbTitle ?? dbFile ?? "")
    .replace(/^.*[/\\]/, "")
    .replace(/\.(db3?|sqlite|pgn)$/i, "");
  const prefixMatch = baseName.match(/^(.+?)[_\-\s]+(?:lichess|chess\.?com)$/i);
  const candidate = prefixMatch?.[1]?.trim().toLowerCase();

  const counts = countPlayersInGames(games);
  if (candidate && counts.has(candidate)) {
    return { player: counts.get(candidate)!.display, platform };
  }

  let top: { display: string; count: number } | null = null;
  for (const entry of counts.values()) {
    if (!top || entry.count > top.count) top = entry;
  }
  if (!top) return null;
  return { player: top.display, platform };
}

function addPhaseSummary(target: PhaseAccumulator, source: PhaseAccuracy) {
  if (source.moveCount > 0 && source.accuracy !== null && source.acpl !== null) {
    target.accuracySum += source.accuracy * source.moveCount;
    target.acplSum += source.acpl * source.moveCount;
    target.count += source.moveCount;
  }
}

export function computePlayerInsights(
  games: NormalizedGame[],
  playerName: string,
): PlayerInsights {
  const target = playerName.trim().toLowerCase();
  const moveCounts = emptyCounts();
  const phaseAcc = emptyPhaseAccumulators();

  let totalGames = 0;
  let wins = 0;
  let draws = 0;
  let losses = 0;
  let analyzedGames = 0;
  const gameTrend: PlayerInsights["gameTrend"] = [];
  let whiteGames = 0;
  let blackGames = 0;
  let whiteAnalyzedGames = 0;
  let blackAnalyzedGames = 0;
  let whiteAccSum = 0;
  let blackAccSum = 0;
  let whiteAcplSum = 0;
  let blackAcplSum = 0;

  interface OpeningAcc {
    key: string;
    eco: string | null;
    name: string | null;
    games: number;
    wins: number;
    draws: number;
    losses: number;
    analyzedGames: number;
    accSum: number;
  }
  const openingMap = new Map<string, OpeningAcc>();

  for (const game of games) {
    const isWhite = game.white?.trim().toLowerCase() === target;
    const isBlack = game.black?.trim().toLowerCase() === target;
    if (!isWhite && !isBlack) continue;

    // Self-play games are skipped for unambiguous side attribution
    if (isWhite && isBlack) continue;

    const color: Color = isWhite ? "white" : "black";
    totalGames += 1;
    if (isWhite) whiteGames += 1;
    else blackGames += 1;

    let outcome: "win" | "draw" | "loss" | null = null;
    if (game.result === "1-0") outcome = isWhite ? "win" : "loss";
    else if (game.result === "0-1") outcome = isBlack ? "win" : "loss";
    else if (game.result === "1/2-1/2") outcome = "draw";

    if (outcome === "win") wins += 1;
    else if (outcome === "draw") draws += 1;
    else if (outcome === "loss") losses += 1;

    const summary = computeGameAccuracy(game.moves);
    const sideAccuracy = color === "white" ? summary.whiteAccuracy : summary.blackAccuracy;
    const sideAcpl = color === "white" ? summary.whiteAcpl : summary.blackAcpl;
    const sideCounts = color === "white" ? summary.whiteCounts : summary.blackCounts;
    const sidePhases = color === "white" ? summary.whitePhases : summary.blackPhases;

    moveCounts.brilliant += sideCounts.brilliant;
    moveCounts.good += sideCounts.good;
    moveCounts.interesting += sideCounts.interesting;
    moveCounts.inaccuracy += sideCounts.inaccuracy;
    moveCounts.mistake += sideCounts.mistake;
    moveCounts.blunder += sideCounts.blunder;

    const isAnalyzed = sideAccuracy !== null && sideAcpl !== null;
    if (isAnalyzed) {
      analyzedGames += 1;
      gameTrend.push({
        index: gameTrend.length + 1,
        date: game.date ?? "",
        opponent: color === "white" ? (game.black || "?") : (game.white || "?"),
        color: color === "white" ? "W" : "B",
        accuracy: sideAccuracy,
        acpl: sideAcpl,
      });
      if (color === "white") {
        whiteAnalyzedGames += 1;
        whiteAccSum += sideAccuracy;
        whiteAcplSum += sideAcpl;
      } else {
        blackAnalyzedGames += 1;
        blackAccSum += sideAccuracy;
        blackAcplSum += sideAcpl;
      }
      addPhaseSummary(phaseAcc.opening, sidePhases.opening);
      addPhaseSummary(phaseAcc.middlegame, sidePhases.middlegame);
      addPhaseSummary(phaseAcc.endgame, sidePhases.endgame);
    }

    const opening = getOpeningLabel(game);
    if (opening) {
      let acc = openingMap.get(opening.key);
      if (!acc) {
        acc = {
          key: opening.key,
          eco: opening.eco,
          name: opening.name,
          games: 0,
          wins: 0,
          draws: 0,
          losses: 0,
          analyzedGames: 0,
          accSum: 0,
        };
        openingMap.set(opening.key, acc);
      }
      acc.games += 1;
      if (outcome === "win") acc.wins += 1;
      else if (outcome === "draw") acc.draws += 1;
      else if (outcome === "loss") acc.losses += 1;
      if (isAnalyzed) {
        acc.analyzedGames += 1;
        acc.accSum += sideAccuracy;
      }
    }
  }

  const decided = wins + draws + losses;
  const scorePct = decided > 0 ? round1(((wins + draws * 0.5) / decided) * 100) : 0;

  const avgAccuracy =
    analyzedGames > 0 ? round1((whiteAccSum + blackAccSum) / analyzedGames) : null;
  const whiteAccuracy =
    whiteAnalyzedGames > 0 ? round1(whiteAccSum / whiteAnalyzedGames) : null;
  const blackAccuracy =
    blackAnalyzedGames > 0 ? round1(blackAccSum / blackAnalyzedGames) : null;
  const avgAcpl =
    analyzedGames > 0 ? round1((whiteAcplSum + blackAcplSum) / analyzedGames) : null;
  const whiteAcpl =
    whiteAnalyzedGames > 0 ? round1(whiteAcplSum / whiteAnalyzedGames) : null;
  const blackAcpl =
    blackAnalyzedGames > 0 ? round1(blackAcplSum / blackAnalyzedGames) : null;

  const phases: GamePhaseAccuracy = {
    opening: finalizePhase(phaseAcc.opening),
    middlegame: finalizePhase(phaseAcc.middlegame),
    endgame: finalizePhase(phaseAcc.endgame),
  };

  const openings: OpeningPerformance[] = Array.from(openingMap.values())
    .map((o) => {
      const oDecided = o.wins + o.draws + o.losses;
      return {
        key: o.key,
        eco: o.eco,
        name: o.name,
        games: o.games,
        wins: o.wins,
        draws: o.draws,
        losses: o.losses,
        scorePct: oDecided > 0 ? round1(((o.wins + o.draws * 0.5) / oDecided) * 100) : 0,
        analyzedGames: o.analyzedGames,
        avgAccuracy: o.analyzedGames > 0 ? round1(o.accSum / o.analyzedGames) : null,
      };
    })
    .sort((a, b) => b.games - a.games || b.scorePct - a.scorePct);

  const frequentOpenings = openings.filter((o) => o.games >= 2);
  const rankingPool = frequentOpenings.length >= 2 ? frequentOpenings : openings;
  const bestOpenings = [...rankingPool]
    .sort((a, b) => {
      if (b.scorePct !== a.scorePct) return b.scorePct - a.scorePct;
      if ((b.avgAccuracy ?? -1) !== (a.avgAccuracy ?? -1)) {
        return (b.avgAccuracy ?? -1) - (a.avgAccuracy ?? -1);
      }
      return b.games - a.games;
    })
    .slice(0, 3);
  const worstOpenings = [...rankingPool]
    .sort((a, b) => {
      if (a.scorePct !== b.scorePct) return a.scorePct - b.scorePct;
      if ((a.avgAccuracy ?? 101) !== (b.avgAccuracy ?? 101)) {
        return (a.avgAccuracy ?? 101) - (b.avgAccuracy ?? 101);
      }
      return b.games - a.games;
    })
    .slice(0, 3);

  const strengths: string[] = [];
  const weaknesses: string[] = [];

  if (avgAccuracy !== null) {
    if (avgAccuracy >= 85) {
      strengths.push(`High overall accuracy (${avgAccuracy}% across ${analyzedGames} analyzed games).`);
    } else if (avgAccuracy < 72) {
      weaknesses.push(`Low overall accuracy (${avgAccuracy}% across ${analyzedGames} analyzed games).`);
    }
  }

  if (whiteAccuracy !== null && blackAccuracy !== null) {
    const gap = round1(whiteAccuracy - blackAccuracy);
    if (gap >= 4) {
      strengths.push(`Stronger with White (${whiteAccuracy}% vs ${blackAccuracy}% with Black).`);
      weaknesses.push(`Black accuracy trails White by ${gap} points.`);
    } else if (gap <= -4) {
      strengths.push(`Stronger with Black (${blackAccuracy}% vs ${whiteAccuracy}% with White).`);
      weaknesses.push(`White accuracy trails Black by ${Math.abs(gap)} points.`);
    }
  }

  const phaseEntries: { label: string; data: PhaseAccuracy }[] = [
    { label: "Opening", data: phases.opening },
    { label: "Middlegame", data: phases.middlegame },
    { label: "Endgame", data: phases.endgame },
  ].filter((p) => p.data.accuracy !== null && p.data.moveCount >= 10);

  if (phaseEntries.length >= 2) {
    const sorted = [...phaseEntries].sort((a, b) => b.data.accuracy! - a.data.accuracy!);
    const bestPhase = sorted[0];
    const worstPhase = sorted[sorted.length - 1];
    if (bestPhase.data.accuracy! - worstPhase.data.accuracy! >= 3) {
      strengths.push(
        `Best phase: ${bestPhase.label} (${bestPhase.data.accuracy}% avg accuracy, ${bestPhase.data.acpl} ACPL).`,
      );
      weaknesses.push(
        `Needs work in ${worstPhase.label} (${worstPhase.data.accuracy}% avg accuracy, ${worstPhase.data.acpl} ACPL).`,
      );
    }
  }

  if (analyzedGames > 0) {
    const blundersPerGame = round1(moveCounts.blunder / analyzedGames);
    const mistakesPerGame = round1(moveCounts.mistake / analyzedGames);
    if (blundersPerGame >= 1.5) {
      weaknesses.push(`Frequent blunders (${blundersPerGame} per analyzed game, ${moveCounts.blunder} total).`);
    } else if (blundersPerGame <= 0.5) {
      strengths.push(`Very few blunders (${blundersPerGame} per analyzed game).`);
    }
    if (mistakesPerGame >= 2.5) {
      weaknesses.push(`High mistake rate (${mistakesPerGame} per analyzed game, ${moveCounts.mistake} total).`);
    }
  }

  if (moveCounts.brilliant > 0) {
    strengths.push(`Found ${moveCounts.brilliant} brilliant move${moveCounts.brilliant === 1 ? "" : "s"} (!!).`);
  }

  if (bestOpenings.length > 0 && bestOpenings[0].scorePct >= 60) {
    strengths.push(
      `Strongest opening: ${bestOpenings[0].key} (${bestOpenings[0].scorePct}% in ${bestOpenings[0].games} game${bestOpenings[0].games === 1 ? "" : "s"}).`,
    );
  }
  if (worstOpenings.length > 0 && worstOpenings[0].scorePct <= 40 && worstOpenings[0].key !== bestOpenings[0]?.key) {
    weaknesses.push(
      `Struggles in ${worstOpenings[0].key} (${worstOpenings[0].scorePct}% in ${worstOpenings[0].games} game${worstOpenings[0].games === 1 ? "" : "s"}).`,
    );
  }

  return {
    player: playerName,
    games: totalGames,
    wins,
    draws,
    losses,
    scorePct,
    analyzedGames,
    gameTrend: gameTrend.reverse().map((point, idx) => ({ ...point, index: idx + 1 })),
    whiteGames,
    blackGames,
    whiteAnalyzedGames,
    blackAnalyzedGames,
    avgAccuracy,
    whiteAccuracy,
    blackAccuracy,
    avgAcpl,
    whiteAcpl,
    blackAcpl,
    moveCounts,
    phases,
    openings,
    bestOpenings,
    worstOpenings,
    strengths,
    weaknesses,
  };
}
