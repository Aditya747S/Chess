/**
 * Lucas Chess' formula files live in IntFiles/Formulas/*.formula. This module
 * only loads them; the parser, evaluator and metric aggregation run in Rust
 * (`src-tauri/src/lucas_formulas.rs`) and are called through
 * `commands.computeLucasMetrics`.
 */

export const LUCAS_FORMULAS = [
  "complexity",
  "efficientmobility",
  "gamestage",
  "materialasymmetry",
  "narrowness",
  "piecesactivity",
  "positionalpressure",
  "simplification",
  "winprobability",
] as const;

export const LUCAS_FORMULA_DIR = "training/library/IntFiles/Formulas";

/**
 * Fetches the shipped formula files. Missing files (packaged apps may not
 * bundle public/training) or a missing fetch simply yield fewer entries.
 */
export async function loadLucasFormulas(
  fetchImpl: typeof fetch | undefined = typeof fetch === "function" ? fetch : undefined,
  baseUrl = "/",
): Promise<Record<string, string>> {
  if (!fetchImpl) return {};
  const root = baseUrl.replace(/\/+$/, "");
  const formulas: Record<string, string> = {};
  await Promise.all(
    LUCAS_FORMULAS.map(async (name) => {
      try {
        const response = await fetchImpl(`${root}/${LUCAS_FORMULA_DIR}/${name}.formula`);
        if (!response.ok) return;
        const text = (await response.text()).trim();
        if (text) formulas[name] = text;
      } catch {
        // A missing formula file just means one metric fewer.
      }
    }),
  );
  return formulas;
}
