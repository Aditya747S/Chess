import { Button, Group, Modal } from "@mantine/core";
import { invoke } from "@tauri-apps/api/core";
import { useContext, useEffect, useState } from "react";
import { useStore } from "zustand";
import { useAtomValue } from "jotai";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { is3dAtom, pieceSetAtom } from "@/state/atoms";
import { getPGN } from "@/utils/chess";
import { normalizePieceSet } from "@/utils/boardAssets";
import { escapeHtml, type PrintDocumentKind } from "@/utils/print";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// In the Tauri webview use the native print command so the OS print dialog opens
// (window.print() is not wired to it on every platform, e.g. macOS).
function printDocument() {
  if (IS_TAURI) {
    invoke("plugin:webview|print").catch(() => window.print());
  } else {
    window.print();
  }
}

export default function PrintController() {
  const store = useContext(TreeStateContext);
  const [document, setDocument] = useState<{ title: string; body: string } | null>(null);
  const root = useStore(store!, (state) => state.root);
  const selectedPieceSet = useAtomValue(pieceSetAtom);
  const is3d = useAtomValue(is3dAtom);
  const pieceSet = normalizePieceSet(selectedPieceSet, is3d);
  useEffect(() => {
    if (!store) return;
    const onPrint = (event: Event) => {
      const kind = (event as CustomEvent<PrintDocumentKind>).detail;
      const { root, headers, currentNode } = store.getState();
      const esc = escapeHtml;
      const meta = `<p class="meta">${esc(headers.white || "White")} — ${esc(headers.black || "Black")} · ${esc(headers.date || "")}</p>`;
      let title = "Print";
      let body = "";

      if (kind === "game") {
        title = "Print Game";
        const pgn = getPGN(root, { headers, glyphs: false, comments: true, variations: true, extraMarkups: false });
        body = `<h1>${esc(headers.event || "Chess Game")}</h1>${meta}<pre>${esc(pgn)}</pre>`;
      } else if (kind === "diagram") {
        title = "Print Diagram";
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
        body = `<h1>Board Position</h1>${meta}<p class="meta">${esc(fen)}</p><div class="cg-wrap print-piece-board${is3d ? " is3d" : ""}">${squares}${boardPieces}</div>`;
      } else if (kind === "scoresheet") {
        title = "Print Scoresheet";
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
        body = `<h1>Scoresheet</h1>${meta}<table><thead><tr><th>No.</th><th>White</th><th>Black</th></tr></thead><tbody>${rows.map((row) => `<tr><td>${row.n}.</td><td>${esc(row.white)}</td><td>${esc(row.black)}</td></tr>`).join("")}</tbody></table>`;
      } else if (kind === "evaluation") {
        title = "Evaluation Profile";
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
        body = `<h1>Evaluation Profile</h1>${meta}${points.length ? `<svg class="eval-chart" viewBox="0 0 ${width} ${height}" xmlns="http://www.w3.org/2000/svg"><line x1="${pad}" y1="${height / 2}" x2="${width-pad}" y2="${height / 2}" stroke="#888" stroke-dasharray="5 5"/><polyline points="${coords}" fill="none" stroke="#2866a0" stroke-width="4"/>${points.map((score, i) => `<circle cx="${x(i)}" cy="${y(score)}" r="5" fill="#2866a0"/>`).join("")}</svg><p class="meta">White advantage · pawns · ${points.length} evaluated moves</p>` : `<p>No saved engine evaluations are available in the move scores yet.</p>`}`;
      }
      setDocument({ title, body });
    };
    window.addEventListener("ag-print", onPrint);
    return () => window.removeEventListener("ag-print", onPrint);
  }, [is3d, store]);

  return <Modal opened={document !== null} onClose={() => setDocument(null)} title={document?.title ?? "Print"} size="lg" centered>
    {document && <>
      <link rel="stylesheet" href={`/pieces${is3d ? "-3d" : ""}/${pieceSet}.css`} />
      <Group justify="flex-end" mb="sm" className="print-controls">
        <Button onClick={printDocument} leftSection={<span aria-hidden="true">⎙</span>}>Print / Save as PDF</Button>
      </Group>
      <div id="print-document" className="print-paper" dangerouslySetInnerHTML={{ __html: document.body }} />
    </>}
  </Modal>;
}
