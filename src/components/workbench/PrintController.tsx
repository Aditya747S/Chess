import { Button, Group, Modal } from "@mantine/core";
import { invoke } from "@tauri-apps/api/core";
import { platform } from "@tauri-apps/plugin-os";
import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAtomValue } from "jotai";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { is3dAtom, customPieceSetsAtom, pieceSetAtom } from "@/state/atoms";
import { getPGN } from "@/utils/chess";
import { normalizePieceSet } from "@/utils/boardAssets";
import { customPieceSetCss } from "@/utils/customPieceSets";
import { escapeHtml, type PrintDocumentKind } from "@/utils/print";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// wry only implements the native print command on macOS; on Linux and Windows
// window.print() is the supported path.
function printDocument() {
  if (IS_TAURI && platform() === "macos") {
    invoke("plugin:webview|print").catch(() => window.print());
  } else {
    window.print();
  }
}

export default function PrintController() {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext);
  const [document, setDocument] = useState<{ title: string; body: string } | null>(null);
  const selectedPieceSet = useAtomValue(pieceSetAtom);
  const customPieceSets = useAtomValue(customPieceSetsAtom);
  const is3d = useAtomValue(is3dAtom);
  const pieceSet = normalizePieceSet(selectedPieceSet, is3d);
  const customPieceSet = is3d
    ? undefined
    : customPieceSets.find((set) => set.id === pieceSet);
  useEffect(() => {
    if (!store) return;
    const onPrint = (event: Event) => {
      const kind = (event as CustomEvent<PrintDocumentKind>).detail;
      const { root, headers, currentNode } = store.getState();
      const esc = escapeHtml;
      const meta = `<p class="meta">${esc(headers.white || t("Fen.White"))} — ${esc(headers.black || t("Fen.Black"))} · ${esc(headers.date || "")}</p>`;
      let title = t("Print.Title");
      let body = "";

      if (kind === "game") {
        title = t("Menu.File.PrintGame");
        const pgn = getPGN(root, { headers, glyphs: false, comments: true, variations: true, extraMarkups: false });
        body = `<h1>${esc(headers.event || t("Print.ChessGame"))}</h1>${meta}<pre>${esc(pgn)}</pre>`;
      } else if (kind === "diagram") {
        title = t("Menu.File.PrintDiagram");
        const fen = currentNode().fen;
        const pieces = fen.split(" ")[0].split("/");
        const roles: Record<string, string> = { k: "king", q: "queen", r: "rook", b: "bishop", n: "knight", p: "pawn" };
        const ranks = pieces.map((rank) => {
          const cells: string[] = [];
          for (const char of rank) {
            if (/\d/.test(char)) cells.push(...Array(Number(char)).fill(""));
            else cells.push(char);
          }
          return cells;
        });
        const squares = ranks.flatMap((rank, row) => rank.map((char, col) => `<div class="print-square ${(row + col) % 2 ? "dark" : "light"}" style="left:${col * 12.5}%;top:${row * 12.5}%"></div>`)).join("");
        const boardPieces = ranks.flatMap((rank, row) => rank.map((char, col) => char ? `<piece class="${char === char.toUpperCase() ? "white" : "black"} ${roles[char.toLowerCase()]}" style="transform:translate(${col * 100}%,${row * 100}%)"></piece>` : "")).join("");
        body = `<h1>${t("Print.BoardPosition")}</h1>${meta}<p class="meta">${esc(fen)}</p><div class="cg-wrap print-piece-board${is3d ? " is3d" : ""}">${squares}${boardPieces}</div>`;
      } else if (kind === "scoresheet") {
        title = t("Menu.File.PrintScoresheet");
        const rows: { n: number; white: string; black: string }[] = [];
        let node = root;
        while (node.children.length) {
          const next = node.children[0];
          const number = Math.ceil(next.halfMoves / 2);
          let row = rows.at(-1);
          if (!row || row.n !== number) { row = { n: number, white: "", black: "" }; rows.push(row); }
          if (next.halfMoves % 2) row.white = next.san ?? "";
          else row.black = next.san ?? "";
          node = next;
        }
        body = `<h1>${t("Print.Scoresheet")}</h1>${meta}<table><thead><tr><th>${t("Print.MoveNumber")}</th><th>${t("Fen.White")}</th><th>${t("Fen.Black")}</th></tr></thead><tbody>${rows.map((row) => `<tr><td>${row.n}.</td><td>${esc(row.white)}</td><td>${esc(row.black)}</td></tr>`).join("")}</tbody></table>`;
      } else if (kind === "evaluation") {
        title = t("Menu.File.PrintEvaluation");
        const points: number[] = [];
        let node = root;
        while (node.children.length) {
          node = node.children[0];
          if (node.score) {
            const value = node.score.value.value;
            const score = node.score.value.type === "mate" ? Math.sign(value) * 10 : value / 100;
            points.push(Math.max(-10, Math.min(10, score)));
          }
        }
        const width = 900, height = 430, pad = 36;
        const x = (index: number) => pad + (points.length < 2 ? 0 : index * (width - 2 * pad) / (points.length - 1));
        const y = (score: number) => pad + (10 - score) * (height - 2 * pad) / 20;
        const coords = points.map((score, index) => `${x(index)},${y(score)}`).join(" ");
        body = `<h1>${t("Menu.File.PrintEvaluation")}</h1>${meta}${points.length ? `<svg class="eval-chart" viewBox="0 0 ${width} ${height}" xmlns="http://www.w3.org/2000/svg"><line x1="${pad}" y1="${height / 2}" x2="${width-pad}" y2="${height / 2}" stroke="#888" stroke-dasharray="5 5"/><polyline points="${coords}" fill="none" stroke="#2866a0" stroke-width="4"/>${points.map((score, i) => `<circle cx="${x(i)}" cy="${y(score)}" r="5" fill="#2866a0"/>`).join("")}</svg><p class="meta">${t("Print.EvaluationSummary", { moves: points.length })}</p>` : `<p>${t("Print.NoEvaluations")}</p>`}`;
      }
      setDocument({ title, body });
    };
    window.addEventListener("ag-print", onPrint);
    return () => window.removeEventListener("ag-print", onPrint);
  }, [is3d, store, t]);

  return <Modal opened={document !== null} onClose={() => setDocument(null)} title={document?.title ?? t("Print.Title")} size="lg" centered>
    {document && <>
      {customPieceSet ? (
        <style>{customPieceSetCss(customPieceSet)}</style>
      ) : (
        <link rel="stylesheet" href={`/pieces${is3d ? "-3d" : ""}/${pieceSet}.css`} />
      )}
      <Group justify="flex-end" mb="sm" className="print-controls">
        <Button onClick={printDocument} leftSection={<span aria-hidden="true">⎙</span>}>{t("Print.PrintSavePdf")}</Button>
      </Group>
      <div id="print-document" className="print-paper" dangerouslySetInnerHTML={{ __html: document.body }} />
    </>}
  </Modal>;
}
