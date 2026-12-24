import type { MosaicNode } from "react-mosaic-component";

/**
 * Wrap the board leaf in a split with the report beside it. The board keeps its
 * parent allocation, so removing the report later collapses back to the original layout.
 */
export function placeReportBesideBoard<T extends string>(
  node: MosaicNode<T>,
  side: "left" | "right",
  board: T,
  report: T,
): MosaicNode<T> {
  if (node === board) {
    return side === "left"
      ? { direction: "row", first: report, second: board, splitPercentage: 45 }
      : { direction: "row", first: board, second: report, splitPercentage: 55 };
  }
  if (typeof node === "string") return node;

  const first = contains(node.first, board);
  const second = contains(node.second, board);
  if (first && !second) {
    return { ...node, first: placeReportBesideBoard(node.first, side, board, report) };
  }
  if (second && !first) {
    return { ...node, second: placeReportBesideBoard(node.second, side, board, report) };
  }
  return node;
}

function contains<T extends string>(node: MosaicNode<T>, id: T): boolean {
  if (typeof node === "string") return node === id;
  return contains(node.first, id) || contains(node.second, id);
}
