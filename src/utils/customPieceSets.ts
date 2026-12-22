export const CUSTOM_PIECE_PREFIX = "custom-";

export const CUSTOM_PIECE_COLORS = ["white", "black"] as const;
export const CUSTOM_PIECE_ROLES = ["pawn", "knight", "bishop", "rook", "queen", "king"] as const;

export type CustomPieceColor = (typeof CUSTOM_PIECE_COLORS)[number];
export type CustomPieceRole = (typeof CUSTOM_PIECE_ROLES)[number];
export type CustomPieceKey = `${CustomPieceColor}-${CustomPieceRole}`;
export type CustomPieceImages = Partial<Record<CustomPieceKey, string>>;

export interface CustomPieceSet {
  id: string;
  name: string;
  images: Record<CustomPieceKey, string>;
  createdAt: number;
}

export const ALL_CUSTOM_PIECE_KEYS: CustomPieceKey[] = CUSTOM_PIECE_COLORS.flatMap((color) =>
  CUSTOM_PIECE_ROLES.map((role) => `${color}-${role}` as CustomPieceKey),
);

export function newCustomPieceSetId(): string {
  return `${CUSTOM_PIECE_PREFIX}${crypto.randomUUID()}`;
}

export function isCustomPieceSetId(value: string | null | undefined): boolean {
  return Boolean(value?.startsWith(CUSTOM_PIECE_PREFIX));
}

export function missingCustomPieces(images: CustomPieceImages): CustomPieceKey[] {
  return ALL_CUSTOM_PIECE_KEYS.filter((key) => !images[key]);
}

/**
 * Stylesheet for a custom set. The board renders pieces as `class="color role"`,
 * so the rules match the shape of the bundled piece stylesheets.
 */
export function customPieceSetCss(set: CustomPieceSet): string {
  return ALL_CUSTOM_PIECE_KEYS.map((key) => {
    const [color, role] = key.split("-");
    const url = set.images[key];
    return url ? `.${role}.${color} { background-image: url('${url}'); }` : "";
  })
    .filter(Boolean)
    .join("\n");
}

/** Role -> image for the hover preview, preferring the white pieces. */
export function customPiecePreview(images: CustomPieceImages): Record<string, string> {
  const preview: Record<string, string> = {};
  for (const role of CUSTOM_PIECE_ROLES) {
    const url = images[`white-${role}`] ?? images[`black-${role}`];
    if (url) preview[role] = url;
  }
  return preview;
}

const COLOR_WORDS: Record<string, CustomPieceColor> = {
  white: "white",
  w: "white",
  black: "black",
  b: "black",
};

const ROLE_WORDS: Record<string, CustomPieceRole> = {
  pawn: "pawn",
  p: "pawn",
  knight: "knight",
  n: "knight",
  bishop: "bishop",
  b: "bishop",
  rook: "rook",
  r: "rook",
  queen: "queen",
  q: "queen",
  king: "king",
  k: "king",
};

/**
 * Reads a piece from a filename: `wK.svg`, `black-queen.png`, `king_white.svg`
 * and `bq.svg` all map to a color/role pair. Returns null when it cannot tell.
 */
export function matchCustomPieceFile(fileName: string): CustomPieceKey | null {
  const base = fileName.replace(/\.[^.]+$/, "").toLowerCase();
  const tokens = base.split(/[^a-z0-9]+/).filter(Boolean);

  // Short codes such as "wk" or "bq".
  if (tokens.length === 1 && tokens[0].length === 2) {
    const color = COLOR_WORDS[tokens[0][0]];
    const role = ROLE_WORDS[tokens[0][1]];
    if (color && role) return `${color}-${role}`;
  }

  let color: CustomPieceColor | undefined;
  let role: CustomPieceRole | undefined;

  // Full words first: "bishop" must not be read as black.
  for (const token of tokens) {
    if (token.length < 2) continue;
    if (!color && COLOR_WORDS[token]) color = COLOR_WORDS[token];
    if (!role && ROLE_WORDS[token]) role = ROLE_WORDS[token];
  }
  for (const token of tokens) {
    if (token.length !== 1) continue;
    if (!color && COLOR_WORDS[token]) color = COLOR_WORDS[token];
    else if (!role && ROLE_WORDS[token]) role = ROLE_WORDS[token];
  }

  // Concatenated names such as "queenwhite".
  if (!role) {
    for (const [word, value] of Object.entries(ROLE_WORDS)) {
      if (word.length > 1 && base.includes(word)) {
        role = value;
        break;
      }
    }
  }
  if (!color) {
    for (const [word, value] of Object.entries(COLOR_WORDS)) {
      if (word.length > 1 && base.includes(word)) {
        color = value;
        break;
      }
    }
  }

  return color && role ? `${color}-${role}` : null;
}
