export type CoachAction = "hint" | "suggestion" | "spy" | "plans" | "clear";

export function dispatchCoachAction(action: CoachAction) {
  window.dispatchEvent(new CustomEvent("ag-coach-action", { detail: { action } }));
}

export function dispatchInsertNullMove() {
  window.dispatchEvent(new CustomEvent("ag-insert-null-move"));
}
