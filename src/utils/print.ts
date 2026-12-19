export type PrintDocumentKind = "game" | "diagram" | "evaluation" | "scoresheet" | "pageSetup" | "printerSetup";

export function escapeHtml(value: string): string {
  return value.replace(/[&<>"']/g, (char) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char]!);
}
