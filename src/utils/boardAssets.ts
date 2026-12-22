import { isCustomPieceSetId } from "./customPieceSets";

export const BOARD_IMAGES_2D = [
  "aero-blue.svg",
  "blue.png",
  "blue2.jpg",
  "blue3.jpg",
  "blue4.svg",
  "blue-marble.jpg",
  "canvas2.jpg",
  "wood.jpg",
  "wood2.jpg",
  "wood3.jpg",
  "wood4.jpg",
  "maple.jpg",
  "maple2.jpg",
  "leather.jpg",
  "green.png",
  "brown.png",
  "pink-pyramid.png",
  "marble.jpg",
  "green-plastic.png",
  "grey.jpg",
  "metal.jpg",
  "olive.jpg",
  "newspaper.svg",
  "purple.png",
  "purple-diag.png",
  "ic.png",
  "horsey.jpg",
  "gray.svg",
];

export const BOARD_IMAGES_3D = [
  "Black-White-Aluminium.png",
  "Brushed-Aluminium.png",
  "China-Blue.png",
  "China-Green.png",
  "China-Grey.png",
  "China-Scarlet.png",
  "China-Yellow.png",
  "Classic-Blue.png",
  "Glass.png",
  "Gold-Silver.png",
  "Green-Glass.png",
  "Jade.png",
  "Light-Wood.png",
  "Marble.png",
  "Power-Coated.png",
  "Purple-Black.png",
  "Rosewood.png",
  "Wax.png",
  "Wood-Glass.png",
  "Woodi.png",
];

export type PieceSetOption = { label: string; value: string };

export const PIECE_SETS_2D: PieceSetOption[] = [
  { label: "Alpha", value: "alpha" },
  { label: "Anarcandy", value: "anarcandy" },
  { label: "Blindfold", value: "blindfold" },
  { label: "California", value: "california" },
  { label: "Cardinal", value: "cardinal" },
  { label: "Cburnett", value: "cburnett" },
  { label: "Chess7", value: "chess7" },
  { label: "Chessnut", value: "chessnut" },
  { label: "Companion", value: "companion" },
  { label: "Disguised", value: "disguised" },
  { label: "Dubrovny", value: "dubrovny" },
  { label: "Fantasy", value: "fantasy" },
  { label: "Fresca", value: "fresca" },
  { label: "Gioco", value: "gioco" },
  { label: "Governor", value: "governor" },
  { label: "Horsey", value: "horsey" },
  { label: "ICpieces", value: "icpieces" },
  { label: "Kiwen Suwi", value: "kiwen-suwi" },
  { label: "Kosal", value: "kosal" },
  { label: "Leipzig", value: "leipzig" },
  { label: "Letter", value: "letter" },
  { label: "Libra", value: "libra" },
  { label: "Maestro", value: "maestro" },
  { label: "Merida", value: "merida" },
  { label: "Pirouetti", value: "pirouetti" },
  { label: "Pixel", value: "pixel" },
  { label: "Reillycraig", value: "reillycraig" },
  { label: "Riohacha", value: "riohacha" },
  { label: "Shapes", value: "shapes" },
  { label: "Spatial", value: "spatial" },
  { label: "Staunty", value: "staunty" },
  { label: "Tatiana", value: "tatiana" },
];

export const PIECE_SETS_3D: PieceSetOption[] = [
  { label: "Basic", value: "Basic" },
  { label: "CubesAndPi", value: "CubesAndPi" },
  { label: "Experimental", value: "Experimental" },
  { label: "Glass", value: "Glass" },
  { label: "Metal", value: "Metal" },
  { label: "ModernJade", value: "ModernJade" },
  { label: "ModernWood", value: "ModernWood" },
  { label: "RedVBlue", value: "RedVBlue" },
  { label: "Staunton", value: "Staunton" },
  { label: "Trimmed", value: "Trimmed" },
  { label: "Wood", value: "Wood" },
];

export function normalizeBoardImage(board: string | null | undefined, is3d: boolean): string {
  const images = is3d ? BOARD_IMAGES_3D : BOARD_IMAGES_2D;
  if (board && images.includes(board)) return board;
  return is3d ? "Classic-Blue.png" : "aero-blue.svg";
}

export function normalizePieceSet(pieceSet: string | null | undefined, is3d: boolean): string {
  // Custom designs are 2D image sets; 3D mode falls back to a bundled set.
  if (!is3d && isCustomPieceSetId(pieceSet)) return pieceSet as string;
  const pieceSets = is3d ? PIECE_SETS_3D : PIECE_SETS_2D;
  if (pieceSet && pieceSets.some((p) => p.value === pieceSet)) return pieceSet;
  return is3d ? "Staunton" : "merida";
}
