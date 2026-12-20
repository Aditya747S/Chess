export type DefaultEngineMatrix = Record<string, Record<string, string>>;

export function getDefaultEngine(
  matrix: DefaultEngineMatrix,
  variant: string,
  speed: string,
): string | null {
  return matrix[variant]?.[speed] || null;
}

export function applyDefaultEngine(
  matrix: DefaultEngineMatrix,
  engineId: string,
  variants: string[],
  speeds: string[],
): DefaultEngineMatrix {
  if (!engineId) return matrix;
  const next = { ...matrix };
  for (const variant of variants) {
    next[variant] = { ...next[variant] };
    for (const speed of speeds) next[variant][speed] = engineId;
  }
  return next;
}
