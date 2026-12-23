export type ThemePresetScheme = "light" | "dark" | "auto";

export type ThemePreset = {
  id: string;
  name: string;
  accent: string;
  /** Base app color; null keeps the default light/dark surfaces. */
  surface?: string | null;
  scheme: ThemePresetScheme;
};

export function addThemePreset(
  presets: ThemePreset[],
  preset: Omit<ThemePreset, "id">,
  id: string = crypto.randomUUID(),
): ThemePreset[] {
  return [...presets, { ...preset, id }];
}

export function removeThemePreset(presets: ThemePreset[], id: string): ThemePreset[] {
  return presets.filter((preset) => preset.id !== id);
}

export function renameThemePreset(presets: ThemePreset[], id: string, name: string): ThemePreset[] {
  return presets.map((preset) => (preset.id === id ? { ...preset, name } : preset));
}
