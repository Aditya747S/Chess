export interface EpdEntry {
  id: string;
  fen: string;
  bestMoves: string[];
  avoidMoves: string[];
  raw: string;
}

/**
 * Parses a standard EPD string into structured positions with `bm`, `am`, and `id`.
 */
export function parseEpd(input: string): EpdEntry[] {
  const entries: EpdEntry[] = [];
  const lines = input.split(/\r?\n/);

  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i].trim();
    if (!raw || raw.startsWith("#")) continue;
    const parts = raw.split(/\s+/);
    if (parts.length < 4) continue;

    const fen = `${parts[0]} ${parts[1]} ${parts[2]} ${parts[3]} 0 1`;
    const opsText = parts.slice(4).join(" ");

    const bmMatch = opsText.match(/\bbm\s+([^;]+)/i);
    const amMatch = opsText.match(/\bam\s+([^;]+)/i);
    const idMatch = opsText.match(/\bid\s+"([^"]+)"/i);

    const bestMoves = bmMatch
      ? bmMatch[1]
          .trim()
          .split(/\s+/)
          .filter(Boolean)
      : [];
    const avoidMoves = amMatch
      ? amMatch[1]
          .trim()
          .split(/\s+/)
          .filter(Boolean)
      : [];
    const id = idMatch ? idMatch[1] : `Position ${entries.length + 1}`;

    entries.push({ id, fen, bestMoves, avoidMoves, raw });
  }

  return entries;
}

export function isEpdHit(entry: EpdEntry, engineSan: string): boolean {
  const normalized = engineSan.replace(/[+#!?]+$/g, "");
  if (entry.bestMoves.length > 0) {
    return entry.bestMoves.some(
      (m) => m.replace(/[+#!?]+$/g, "") === normalized,
    );
  }
  if (entry.avoidMoves.length > 0) {
    return !entry.avoidMoves.some(
      (m) => m.replace(/[+#!?]+$/g, "") === normalized,
    );
  }
  return false;
}
