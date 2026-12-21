import { ScrollArea } from "@mantine/core";
import { useAtomValue } from "jotai";
import { useContext, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { moveNotationTypeAtom } from "@/state/atoms";
import { workbenchOpeningAtom } from "@/state/workbench";
import { addPieceSymbol } from "@/utils/annotation";
import { makeLan } from "@/utils/chess";
import type { TreeNode } from "@/utils/treeReducer";
import classes from "./WorkbenchPanels.module.css";

interface ScoreMove {
  text: string;
  path: number[];
  isCurrent: boolean;
}

interface ScoreRow {
  number: number;
  white?: ScoreMove;
  black?: ScoreMove;
}

const MOVES_PER_BLOCK = 20;

function pathsEqual(a: number[], b: number[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function playerLabel(name: string, elo?: number | null): string {
  const clean = name && name !== "?" ? name : "";
  const rating = elo ? ` (${elo})` : "";
  return `${clean}${rating}`.trim();
}

function ScoreGrid({
  rows,
  start,
  onMove,
}: {
  rows: ScoreRow[];
  start: number;
  onMove: (path: number[]) => void;
}) {
  const slots = Array.from({ length: MOVES_PER_BLOCK }, (_, index) => start + index);
  const renderMove = (move?: ScoreMove) =>
    move ? (
      <button
        type="button"
        className={`${classes.scoreMove} ${move.isCurrent ? classes.scoreMoveCurrent : ""}`}
        onClick={() => onMove(move.path)}
      >
        {move.text}
      </button>
    ) : null;

  return (
    <table className={classes.scoreGrid}>
      <tbody>
        {slots.map((slot) => {
          const row = rows[slot];
          const number = row?.number ?? slot + 1;
          return (
            <tr key={slot} className={classes.scoreGridRow}>
              <td className={classes.scoreGridNum}>
                {row?.black && !row.white ? `${number}...` : number}
              </td>
              <td className={classes.scoreGridCell}>{renderMove(row?.white)}</td>
              <td className={classes.scoreGridCell}>{renderMove(row?.black)}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

/** Classic over-the-board scoresheet: player/detail header plus 20-move columns. */
export function ScoreSheet() {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const root = useStore(store, (s) => s.root);
  const position = useStore(store, (s) => s.position);
  const headers = useStore(store, (s) => s.headers);
  const goToMove = useStore(store, (s) => s.goToMove);
  const moveNotationType = useAtomValue(moveNotationTypeAtom);
  const opening = useAtomValue(workbenchOpeningAtom);

  const rows = useMemo(() => {
    const result: ScoreRow[] = [];
    let current: TreeNode = root;
    const path: number[] = [];

    while (current.children.length > 0) {
      const next = current.children[0];
      path.push(0);
      const isCurrent = pathsEqual(path, position);
      const raw = moveNotationType === "lan" ? makeLan(next) : next.san || "";
      const text =
        (moveNotationType === "symbols" && raw !== "NULL" ? addPieceSymbol(raw) : raw) +
        (next.annotations.length > 0 ? next.annotations.join("") : "");
      const moveNumber = Math.ceil(next.halfMoves / 2);
      const move: ScoreMove = { text, path: [...path], isCurrent };

      if (next.halfMoves % 2 === 1) {
        result.push({ number: moveNumber, white: move });
      } else {
        let row = result[result.length - 1];
        if (!row || row.number !== moveNumber || row.black) {
          row = { number: moveNumber };
          result.push(row);
        }
        row.black = move;
      }
      current = next;
    }

    return result;
  }, [root, position, moveNotationType]);

  const blocks = Math.max(1, Math.ceil(rows.length / MOVES_PER_BLOCK));
  const whiteName = playerLabel(headers.white, headers.white_elo) || t("Fen.White");
  const blackName = playerLabel(headers.black, headers.black_elo) || t("Fen.Black");
  const resultLabel = headers.result && headers.result !== "*" ? headers.result : "–";
  const eventLabel = headers.event || t("ScoreSheet.CasualGame");
  const roundLabel = headers.round || "–";
  const dateLabel = headers.date && headers.date !== "????.??.??" ? headers.date : "–";
  const ecoLabel = [headers.eco, opening].filter(Boolean).join("  ");

  return (
    <div className={classes.scoreSheetWrap}>
      <ScrollArea type="always" flex={1} h="100%" style={{ minHeight: 0, minWidth: 0 }} scrollbars="y" offsetScrollbars scrollbarSize={7}>
        <div className={classes.scorePaper}>
          <div className={classes.scorePlayersRow}>
            <div className={classes.scorePlayer}>
              <span className={`${classes.scoreSideMark} ${classes.scoreSideWhite}`} />
              <span className={classes.scorePlayerName}>{whiteName}</span>
            </div>
            <div className={classes.scorePlayer}>
              <span className={`${classes.scoreSideMark} ${classes.scoreSideBlack}`} />
              <span className={classes.scorePlayerName}>{blackName}</span>
            </div>
          </div>

          <div className={classes.scoreFieldRow}>
            <span className={classes.scoreFieldLabel}>{t("ScoreSheet.Tournament")}</span>
            <span className={classes.scoreFieldValue}>{eventLabel}</span>
          </div>

          <div className={classes.scoreFieldSplit}>
            <div className={classes.scoreFieldRow}>
              <span className={classes.scoreFieldLabel}>{t("ScoreSheet.Round")}</span>
              <span className={classes.scoreFieldValue}>{roundLabel}</span>
            </div>
            <div className={classes.scoreFieldRow}>
              <span className={classes.scoreFieldLabel}>{t("Common.Date")}</span>
              <span className={classes.scoreFieldValue}>{dateLabel}</span>
            </div>
            <div className={classes.scoreFieldRow}>
              <span className={classes.scoreFieldLabel}>{t("ScoreSheet.Result")}</span>
              <span className={classes.scoreFieldValue}>{resultLabel}</span>
            </div>
          </div>

          <div className={classes.scoreFieldRow}>
            <span className={classes.scoreFieldLabel}>{t("ScoreSheet.ECO")}</span>
            <span className={classes.scoreFieldValue}>{ecoLabel || "–"}</span>
          </div>

          <div className={classes.scoreBlocks}>
            {Array.from({ length: blocks }, (_, block) => (
              <ScoreGrid
                key={block}
                rows={rows}
                start={block * MOVES_PER_BLOCK}
                onMove={goToMove}
              />
            ))}
          </div>
        </div>
      </ScrollArea>
    </div>
  );
}

export default ScoreSheet;
