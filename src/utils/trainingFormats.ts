/**
 * Readers for the plain-text training collections we ship and import.
 * Files stay in their original format; these only parse them in memory.
 */

export type FnsEntry = {
  fen: string;
  label: string;
  solution: string;
};

export type IniEndingEntry = {
  section: string;
  fen: string;
  label: string;
  moves: string[];
};

/** Completes a placement-only / partial FEN with the usual defaults. */
export function normalizeFen(fen: string): string {
  const parts = fen.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return "";
  const defaults = ["w", "-", "-", "0", "1"];
  while (parts.length < 6) parts.push(defaults[parts.length - 1]);
  return parts.slice(0, 6).join(" ");
}

function isComment(line: string): boolean {
  return line.startsWith("#") || line.startsWith(";") || line.startsWith("//");
}

/**
 * `.fns` lines are `FEN|label|solution`. The solution is a PGN fragment and
 * may itself contain `|`, so only the first two separators are split.
 */
export function parseFns(text: string): FnsEntry[] {
  const entries: FnsEntry[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || isComment(line)) continue;
    const [fen, label = "", ...rest] = line.split("|");
    const normalized = normalizeFen(fen);
    if (!normalized) continue;
    entries.push({ fen: normalized, label: label.trim(), solution: rest.join("|").trim() });
  }
  return entries;
}

/**
 * Endgame catalogs are INI-like: `[M3]` sections with one entry per line,
 * either a bare FEN or `FEN|label|solution moves`.
 */
export function parseEndingsIni(text: string): IniEndingEntry[] {
  const entries: IniEndingEntry[] = [];
  let section = "";
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || isComment(line)) continue;
    const header = line.match(/^\[(.+)]$/);
    if (header) {
      section = header[1].trim();
      continue;
    }
    const [fen, label = "", moves = ""] = line.split("|");
    const normalized = normalizeFen(fen);
    if (!normalized) continue;
    entries.push({
      section,
      fen: normalized,
      label: label.trim(),
      moves: moves.trim() ? moves.trim().split(/\s+/) : [],
    });
  }
  return entries;
}
