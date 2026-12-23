/**
 * Reader for Lucas Chess' Everest expedition data.
 *
 * The three `.str` files are Python literals: a list of tourney dicts, each
 * with a `TOURNEY` name and `GAMES`, and every game carries `LABELS` and an
 * `XPV` move string. `XPV` packs each UCI move into two characters (plus one
 * for a promotion), see `pv_xpv_c` in Lucas Chess' irina/util.c.
 */

export type EverestGame = {
  labels: Record<string, string>;
  /** Start position when the game does not begin from the initial one. */
  fen?: string;
  /** UCI moves decoded from XPV. */
  moves: string[];
};

export type EverestTour = {
  name: string;
  games: EverestGame[];
};

const FILES = "abcdefgh";
const PROMOTIONS: Record<string, string> = { "2": "q", "3": "r", "4": "b", "5": "n" };

function squareAt(code: number): string | null {
  const square = code - 58;
  if (square < 0 || square > 63) return null;
  return FILES[square % 8] + (Math.floor(square / 8) + 1);
}

/**
 * Decodes one XPV string. A leading `|fen|` (Lucas Chess writes it when the
 * game starts from a custom position) is split off, the rest is a move list.
 */
export function decodeXpv(xpv: string): { fen?: string; moves: string[] } {
  let text = xpv.trim();
  let fen: string | undefined;
  if (text.startsWith("|")) {
    const end = text.indexOf("|", 1);
    if (end > 0) {
      fen = text.slice(1, end);
      text = text.slice(end + 1);
    }
  }
  const moves: string[] = [];
  let i = 0;
  while (i + 1 < text.length) {
    const from = squareAt(text.charCodeAt(i));
    const to = squareAt(text.charCodeAt(i + 1));
    if (!from || !to) break;
    let uci = from + to;
    i += 2;
    const promotion = PROMOTIONS[text[i]];
    if (promotion) {
      uci += promotion;
      i++;
    }
    moves.push(uci);
  }
  return { fen, moves };
}

// ------------------------------------------------------- Python literal reader

class LiteralParser {
  private index = 0;

  constructor(private readonly text: string) {}

  parse(): unknown {
    const value = this.value();
    this.ws();
    if (this.index < this.text.length) throw new Error("trailing input");
    return value;
  }

  private ws() {
    while (this.index < this.text.length && /\s/.test(this.text[this.index])) this.index++;
  }

  private value(): unknown {
    this.ws();
    const ch = this.text[this.index];
    if (ch === "'" || ch === '"') return this.string(ch);
    if (ch === "[") return this.list();
    if (ch === "{") return this.dict();
    if (ch === "(") return this.tuple();
    return this.atom();
  }

  private string(quote: string): string {
    this.index++; // opening quote
    let out = "";
    while (this.index < this.text.length) {
      const ch = this.text[this.index++];
      if (ch === quote) return out;
      if (ch !== "\\") {
        out += ch;
        continue;
      }
      const escaped = this.text[this.index++];
      switch (escaped) {
        case "n":
          out += "\n";
          break;
        case "t":
          out += "\t";
          break;
        case "r":
          out += "\r";
          break;
        case "x":
          out += String.fromCharCode(Number.parseInt(this.text.slice(this.index, this.index + 2), 16));
          this.index += 2;
          break;
        case "u":
          out += String.fromCharCode(Number.parseInt(this.text.slice(this.index, this.index + 4), 16));
          this.index += 4;
          break;
        default:
          out += escaped;
      }
    }
    throw new Error("unterminated string");
  }

  private list(): unknown[] {
    this.index++; // [
    const out: unknown[] = [];
    for (;;) {
      this.ws();
      if (this.text[this.index] === "]") {
        this.index++;
        return out;
      }
      out.push(this.value());
      this.ws();
      if (this.text[this.index] === ",") this.index++;
    }
  }

  private tuple(): unknown[] {
    this.index++; // (
    const out: unknown[] = [];
    for (;;) {
      this.ws();
      if (this.text[this.index] === ")") {
        this.index++;
        return out;
      }
      out.push(this.value());
      this.ws();
      if (this.text[this.index] === ",") this.index++;
    }
  }

  private dict(): Record<string, unknown> {
    this.index++; // {
    const out: Record<string, unknown> = {};
    for (;;) {
      this.ws();
      if (this.text[this.index] === "}") {
        this.index++;
        return out;
      }
      const key = this.value();
      this.ws();
      if (this.text[this.index] === ":") this.index++;
      const value = this.value();
      if (typeof key === "string") out[key] = value;
      this.ws();
      if (this.text[this.index] === ",") this.index++;
    }
  }

  private atom(): unknown {
    const start = this.index;
    while (this.index < this.text.length && !/[\s,\]}:]/.test(this.text[this.index])) this.index++;
    const word = this.text.slice(start, this.index);
    if (word === "True") return true;
    if (word === "False") return false;
    if (word === "None") return null;
    const number = Number(word);
    if (word && Number.isFinite(number)) return number;
    throw new Error(`unexpected token ${word}`);
  }
}

function labelMap(raw: unknown): Record<string, string> {
  const labels: Record<string, string> = {};
  if (!Array.isArray(raw)) return labels;
  for (const pair of raw) {
    if (Array.isArray(pair) && pair.length >= 2) labels[String(pair[0])] = String(pair[1]);
  }
  return labels;
}

/** Parses one `.str` file. Empty or unreadable text yields no tours. */
export function parseEverestStr(text: string): EverestTour[] {
  if (!text.trim()) return [];
  let value: unknown;
  try {
    value = new LiteralParser(text).parse();
  } catch {
    return [];
  }
  if (!Array.isArray(value)) return [];
  const tours: EverestTour[] = [];
  for (const entry of value) {
    if (!entry || typeof entry !== "object") continue;
    const record = entry as Record<string, unknown>;
    if (!Array.isArray(record.GAMES)) continue;
    const games: EverestGame[] = [];
    for (const raw of record.GAMES) {
      if (!raw || typeof raw !== "object") continue;
      const game = raw as Record<string, unknown>;
      if (typeof game.XPV !== "string") continue;
      const labels = labelMap(game.LABELS);
      const decoded = decodeXpv(game.XPV);
      if (decoded.moves.length === 0) continue;
      games.push({ labels, fen: decoded.fen ?? labels.FEN, moves: decoded.moves });
    }
    if (games.length > 0) {
      tours.push({ name: typeof record.TOURNEY === "string" ? record.TOURNEY : "", games });
    }
  }
  return tours;
}
