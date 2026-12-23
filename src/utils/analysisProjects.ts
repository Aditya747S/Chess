import { commands, type ProjectSummary, type Result, type StoredEvaluation } from "@/bindings";

export type { ProjectSummary, StoredEvaluation };

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function expectOk<T>(result: Result<T, string>): T {
  if (result.status === "ok") return result.data;
  throw new Error(result.error);
}

export async function listProjects(): Promise<ProjectSummary[]> {
  if (!IS_TAURI) return [];
  return expectOk(await commands.listProjects());
}

export async function createProject(name: string): Promise<ProjectSummary> {
  // Browser dev has no SQLite backend; keep the modal usable without persistence.
  if (!IS_TAURI) {
    return { id: crypto.randomUUID(), name, updatedAt: Date.now(), evaluations: 0 };
  }
  return expectOk(await commands.createProject(name));
}

export async function deleteProject(id: string): Promise<void> {
  if (!IS_TAURI) return;
  expectOk(await commands.deleteProject(id));
}

export async function queryPosition(
  projectId: string,
  positionKey: string,
): Promise<StoredEvaluation[]> {
  if (!IS_TAURI) return [];
  return expectOk(await commands.queryPosition(projectId, positionKey));
}

export async function appendEvaluations(
  projectId: string,
  evaluations: StoredEvaluation[],
): Promise<ProjectSummary | null> {
  if (!IS_TAURI) return null;
  return expectOk(await commands.appendEvaluations(projectId, evaluations));
}
