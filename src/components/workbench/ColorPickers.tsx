import {
  Button,
  ColorPicker,
  Group,
  Popover,
  SegmentedControl,
  SimpleGrid,
  Stack,
  Text,
  TextInput,
  UnstyledButton,
  useComputedColorScheme,
  useMantineColorScheme,
} from "@mantine/core";
import { IconChevronDown, IconRotateClockwise } from "@tabler/icons-react";
import { useAtom, useAtomValue } from "jotai";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  type BoardSquareTexture,
  customAccentColorAtom,
  customBoardBgAtom,
  customBoardColorsAtom,
  customBoardTexturesAtom,
  customSurfaceColorAtom,
} from "@/state/atoms";
import { getSquareSwatchStyle } from "@/utils/boardTextures";

export const DEFAULT_LIGHT_SQUARE = "#f0d9b5";
export const DEFAULT_DARK_SQUARE = "#748ab5";

export const BOARD_TEXTURE_OPTIONS: {
  value: BoardSquareTexture;
  label: string;
  desc: string;
}[] = [
  { value: "flat", label: "Flat", desc: "Clean solid color" },
  { value: "glossy", label: "Glossy", desc: "Bright lacquered shine" },
  { value: "metallic", label: "Metallic", desc: "Bright brushed sheen" },
  { value: "dull", label: "Dull / Matte", desc: "Soft muted low-glare" },
  { value: "wood", label: "Wooden", desc: "Natural timber grain" },
  { value: "marble", label: "Marble", desc: "Polished veined stone" },
  { value: "linen", label: "Linen", desc: "Woven cloth weave" },
  { value: "leather", label: "Leather", desc: "Pebbled matte hide" },
];

// Translation keys for the module-level texture list above, resolved in the component.
const TEXTURE_KEYS: Record<BoardSquareTexture, string> = {
  flat: "Workbench.Texture.Flat",
  glossy: "Workbench.Texture.Glossy",
  metallic: "Workbench.Texture.Metallic",
  dull: "Workbench.Texture.Dull",
  wood: "Workbench.Texture.Wooden",
  marble: "Workbench.Texture.Marble",
  linen: "Workbench.Texture.Linen",
  leather: "Workbench.Texture.Leather",
};

const BOARD_COLOR_SWATCHES = [
  "#f0d9b5",
  "#eeeed2",
  "#f3f4f6",
  "#eae6dd",
  "#e8ceab",
  "#d8d8d8",
  "#748ab5",
  "#769656",
  "#b58863",
  "#546f82",
  "#6d6655",
  "#4b5563",
];

const ACCENT_SWATCHES = [
  "#2563a8",
  "#4f46e5",
  "#7c3aed",
  "#0d9488",
  "#16a34a",
  "#d97706",
  "#e11d48",
  "#dc2626",
  "#0284c7",
  "#475569",
];

const HEX_REGEX = /^#[0-9a-fA-F]{6}$/;

function normalizeHex(value: string, fallback: string): string {
  const trimmed = value.trim();
  if (HEX_REGEX.test(trimmed)) return trimmed.toLowerCase();
  return fallback;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  const n = Number.parseInt(clean, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function rgbToHex(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return "#" + [clamp(r), clamp(g), clamp(b)].map((c) => c.toString(16).padStart(2, "0")).join("");
}

function mixHex(a: string, b: string, weightB: number): string {
  const [r1, g1, b1] = hexToRgb(a);
  const [r2, g2, b2] = hexToRgb(b);
  const w = Math.max(0, Math.min(1, weightB));
  return rgbToHex(r1 * (1 - w) + r2 * w, g1 * (1 - w) + g2 * w, b1 * (1 - w) + b2 * w);
}

function hexToRgba(hex: string, alpha: number): string {
  const [r, g, b] = hexToRgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function getRelativeLuminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function getCoordColorForSquare(squareHex: string): string {
  const lum = getRelativeLuminance(normalizeHex(squareHex, "#808080"));
  return lum > 0.45 ? "rgba(20, 28, 40, 0.78)" : "rgba(255, 255, 255, 0.88)";
}

function desaturateHex(hex: string, amount: number): string {
  const [r, g, b] = hexToRgb(hex);
  const lum = 0.299 * r + 0.587 * g + 0.114 * b;
  const a = Math.max(0, Math.min(1, amount));
  return rgbToHex(r + (lum - r) * a, g + (lum - g) * a, b + (lum - b) * a);
}

function squareTextureDefs(id: string, texture: BoardSquareTexture, baseHex: string): string {
  const isLight = getRelativeLuminance(baseHex) > 0.45;
  const darkTint = mixHex(baseHex, "#0b1018", 0.28);
  const deepTint = mixHex(baseHex, "#05070b", 0.44);
  const brightSpec = mixHex(baseHex, "#ffffff", isLight ? 0.82 : 0.62);
  const midHighlight = mixHex(baseHex, "#ffffff", isLight ? 0.42 : 0.34);
  const softLight = mixHex(baseHex, "#ffffff", isLight ? 0.26 : 0.22);
  const dullBase = mixHex(desaturateHex(baseHex, 0.48), isLight ? "#c9c4bc" : "#5e6268", 0.18);
  const dullShade = mixHex(dullBase, "#1f2226", 0.12);
  const coolMetalDark = mixHex(baseHex, "#1a2230", isLight ? 0.22 : 0.34);
  const coolMetalBright = mixHex(baseHex, "#f8fbff", isLight ? 0.86 : 0.68);
  const bevelTop = isLight ? "rgba(255,255,255,0.55)" : "rgba(255,255,255,0.28)";
  const bevelBot = isLight ? "rgba(0,0,0,0.12)" : "rgba(0,0,0,0.34)";

  switch (texture) {
    case "glossy":
      return (
        `<linearGradient id="${id}-bg" x1="0%" y1="0%" x2="0%" y2="100%">` +
        `<stop offset="0%" stop-color="${midHighlight}"/>` +
        `<stop offset="48%" stop-color="${baseHex}"/>` +
        `<stop offset="100%" stop-color="${darkTint}"/>` +
        `</linearGradient>` +
        `<linearGradient id="${id}-shine" x1="0%" y1="0%" x2="0%" y2="100%">` +
        `<stop offset="0%" stop-color="#ffffff" stop-opacity="${isLight ? 0.68 : 0.46}"/>` +
        `<stop offset="55%" stop-color="#ffffff" stop-opacity="${isLight ? 0.14 : 0.08}"/>` +
        `<stop offset="100%" stop-color="#ffffff" stop-opacity="0"/>` +
        `</linearGradient>` +
        `<pattern id="${id}" width="100" height="100" patternUnits="userSpaceOnUse">` +
        `<rect width="100" height="100" fill="url(#${id}-bg)"/>` +
        `<path d="M0 0h100v42C72 56 28 56 0 42Z" fill="url(#${id}-shine)"/>` +
        `<rect x="1.5" y="1.5" width="97" height="97" fill="none" stroke="${bevelTop}" stroke-width="1.5"/>` +
        `<path d="M0 99h100M99 0v100" stroke="${bevelBot}" stroke-width="2"/>` +
        `</pattern>`
      );
    case "metallic":
      return (
        `<linearGradient id="${id}-sheen" x1="0%" y1="0%" x2="100%" y2="100%">` +
        `<stop offset="0%" stop-color="${coolMetalDark}"/>` +
        `<stop offset="18%" stop-color="${baseHex}"/>` +
        `<stop offset="34%" stop-color="${coolMetalBright}"/>` +
        `<stop offset="46%" stop-color="${midHighlight}"/>` +
        `<stop offset="62%" stop-color="${coolMetalDark}"/>` +
        `<stop offset="78%" stop-color="${baseHex}"/>` +
        `<stop offset="92%" stop-color="${brightSpec}"/>` +
        `<stop offset="100%" stop-color="${coolMetalDark}"/>` +
        `</linearGradient>` +
        `<filter id="${id}-brush" x="0%" y="0%" width="100%" height="100%">` +
        `<feTurbulence type="fractalNoise" baseFrequency="0.015 0.92" numOctaves="2" seed="7" result="n"/>` +
        `<feColorMatrix type="saturate" values="0" in="n" result="g"/>` +
        `<feComponentTransfer in="g" result="c"><feFuncA type="linear" slope="0.22"/></feComponentTransfer>` +
        `</filter>` +
        `<pattern id="${id}" width="100" height="100" patternUnits="userSpaceOnUse">` +
        `<rect width="100" height="100" fill="url(#${id}-sheen)"/>` +
        `<rect width="100" height="100" fill="#ffffff" filter="url(#${id}-brush)" opacity="0.5"/>` +
        `<rect width="100" height="100" fill="${deepTint}" opacity="0.06"/>` +
        `<path d="M0 1h100M1 0v100" stroke="${bevelTop}" stroke-width="2"/>` +
        `<path d="M0 99h100M99 0v100" stroke="${bevelBot}" stroke-width="2.2"/>` +
        `</pattern>`
      );
    case "dull":
      return (
        `<radialGradient id="${id}-mat" cx="50%" cy="50%" r="72%">` +
        `<stop offset="0%" stop-color="${dullBase}"/>` +
        `<stop offset="100%" stop-color="${dullShade}"/>` +
        `</radialGradient>` +
        `<filter id="${id}-grain" x="0%" y="0%" width="100%" height="100%">` +
        `<feTurbulence type="fractalNoise" baseFrequency="0.85" numOctaves="2" seed="11" result="n"/>` +
        `<feColorMatrix type="saturate" values="0" in="n" result="g"/>` +
        `<feComponentTransfer in="g" result="c"><feFuncA type="linear" slope="0.16"/></feComponentTransfer>` +
        `</filter>` +
        `<pattern id="${id}" width="100" height="100" patternUnits="userSpaceOnUse">` +
        `<rect width="100" height="100" fill="url(#${id}-mat)"/>` +
        `<rect width="100" height="100" fill="#2c2d30" filter="url(#${id}-grain)"/>` +
        `<rect width="100" height="100" fill="none" stroke="rgba(0,0,0,0.08)" stroke-width="1"/>` +
        `</pattern>`
      );
    case "wood":
      return (
        `<linearGradient id="${id}-wbg" x1="0%" y1="0%" x2="0%" y2="100%">` +
        `<stop offset="0%" stop-color="${softLight}"/>` +
        `<stop offset="50%" stop-color="${baseHex}"/>` +
        `<stop offset="100%" stop-color="${darkTint}"/>` +
        `</linearGradient>` +
        `<filter id="${id}-wf" x="0%" y="0%" width="100%" height="100%">` +
        `<feTurbulence type="fractalNoise" baseFrequency="0.018 0.16" numOctaves="3" seed="4" result="n"/>` +
        `<feColorMatrix type="matrix" values="0.33 0.33 0.33 0 0  0.33 0.33 0.33 0 0  0.33 0.33 0.33 0 0  0 0 0 0.55 0" in="n" result="g"/>` +
        `</filter>` +
        `<pattern id="${id}" width="100" height="100" patternUnits="userSpaceOnUse">` +
        `<rect width="100" height="100" fill="url(#${id}-wbg)"/>` +
        `<rect width="100" height="100" fill="${deepTint}" filter="url(#${id}-wf)" opacity="0.58"/>` +
        `<path d="M-4 14 Q28 8 56 15 T104 12 M-4 39 Q32 32 62 41 T104 37 M-4 66 Q24 58 58 68 T104 64 M-4 88 Q30 82 64 90 T104 86" stroke="${deepTint}" stroke-width="1.3" fill="none" opacity="0.22"/>` +
        `<path d="M-4 26 Q30 22 60 28 T104 24 M-4 52 Q26 48 56 54 T104 51 M-4 77 Q34 73 66 79 T104 75" stroke="${midHighlight}" stroke-width="0.9" fill="none" opacity="0.18"/>` +
        `<rect x="0.5" y="0.5" width="99" height="99" fill="none" stroke="rgba(0,0,0,0.12)" stroke-width="1"/>` +
        `</pattern>`
      );
    case "marble":
      return (
        `<linearGradient id="${id}-mbg" x1="0%" y1="0%" x2="100%" y2="100%">` +
        `<stop offset="0%" stop-color="${softLight}"/>` +
        `<stop offset="55%" stop-color="${baseHex}"/>` +
        `<stop offset="100%" stop-color="${darkTint}"/>` +
        `</linearGradient>` +
        `<filter id="${id}-mf" x="0%" y="0%" width="100%" height="100%">` +
        `<feTurbulence type="fractalNoise" baseFrequency="0.032 0.028" numOctaves="3" seed="17" result="n"/>` +
        `<feColorMatrix type="matrix" values="0.33 0.33 0.33 0 0  0.33 0.33 0.33 0 0  0.33 0.33 0.33 0 0  0 0 0 0.5 0" in="n" result="g"/>` +
        `</filter>` +
        `<pattern id="${id}" width="100" height="100" patternUnits="userSpaceOnUse">` +
        `<rect width="100" height="100" fill="url(#${id}-mbg)"/>` +
        `<rect width="100" height="100" fill="${midHighlight}" filter="url(#${id}-mf)" opacity="0.55"/>` +
        `<path d="M-4 78 Q18 54 42 58 T78 34 T106 14" stroke="${deepTint}" stroke-width="1.4" fill="none" opacity="0.28"/>` +
        `<path d="M4 98 Q30 74 52 76 T94 42" stroke="${darkTint}" stroke-width="0.9" fill="none" opacity="0.24"/>` +
        `<path d="M-6 26 Q24 38 48 22 T106 46" stroke="${brightSpec}" stroke-width="1.6" fill="none" opacity="0.32"/>` +
        `<path d="M18 4 Q42 26 70 18 T104 6" stroke="${brightSpec}" stroke-width="0.8" fill="none" opacity="0.24"/>` +
        `<rect x="0.5" y="0.5" width="99" height="99" fill="none" stroke="${bevelTop}" stroke-width="1"/>` +
        `</pattern>`
      );
    case "linen":
      return (
        `<pattern id="${id}" width="12" height="12" patternUnits="userSpaceOnUse">` +
        `<rect width="12" height="12" fill="${baseHex}"/>` +
        `<rect x="0" y="0" width="6" height="6" fill="${midHighlight}" opacity="0.16"/>` +
        `<rect x="6" y="6" width="6" height="6" fill="${darkTint}" opacity="0.14"/>` +
        `<path d="M0 2.5h12M0 8.5h12" stroke="${darkTint}" stroke-width="1.1" opacity="0.28"/>` +
        `<path d="M2.5 0v12M8.5 0v12" stroke="${brightSpec}" stroke-width="1.0" opacity="0.24"/>` +
        `<path d="M0 5.5h12M0 11.5h12" stroke="${softLight}" stroke-width="0.7" opacity="0.2"/>` +
        `<path d="M5.5 0v12M11.5 0v12" stroke="${deepTint}" stroke-width="0.7" opacity="0.2"/>` +
        `</pattern>`
      );
    case "leather":
      return (
        `<radialGradient id="${id}-lbg" cx="35%" cy="30%" r="85%">` +
        `<stop offset="0%" stop-color="${softLight}"/>` +
        `<stop offset="60%" stop-color="${baseHex}"/>` +
        `<stop offset="100%" stop-color="${darkTint}"/>` +
        `</radialGradient>` +
        `<filter id="${id}-lf" x="0%" y="0%" width="100%" height="100%">` +
        `<feTurbulence type="turbulence" baseFrequency="0.24" numOctaves="2" seed="9" result="n"/>` +
        `<feColorMatrix type="saturate" values="0" in="n" result="g"/>` +
        `<feComponentTransfer in="g" result="c"><feFuncA type="linear" slope="0.28"/></feComponentTransfer>` +
        `</filter>` +
        `<pattern id="${id}" width="100" height="100" patternUnits="userSpaceOnUse">` +
        `<rect width="100" height="100" fill="url(#${id}-lbg)"/>` +
        `<rect width="100" height="100" fill="${deepTint}" filter="url(#${id}-lf)" opacity="0.65"/>` +
        `<rect x="1" y="1" width="98" height="98" fill="none" stroke="rgba(0,0,0,0.16)" stroke-width="1.4"/>` +
        `</pattern>`
      );
    case "flat":
    default:
      return `<pattern id="${id}" width="100" height="100" patternUnits="userSpaceOnUse"><rect width="100" height="100" fill="${baseHex}"/></pattern>`;
  }
}

export function buildSquareSwatchDataUrl(hex: string, texture: BoardSquareTexture): string {
  const c = normalizeHex(hex, DEFAULT_LIGHT_SQUARE);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><defs>${squareTextureDefs("t", texture, c)}</defs><rect width="100" height="100" fill="url(#t)"/></svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

export function buildBoardPatternDataUrl(
  light: string,
  dark: string,
  textures?: { light: BoardSquareTexture; dark: BoardSquareTexture } | null,
): string {
  const l = normalizeHex(light, DEFAULT_LIGHT_SQUARE);
  const d = normalizeHex(dark, DEFAULT_DARK_SQUARE);
  const lTex = textures?.light ?? "flat";
  const dTex = textures?.dark ?? "flat";
  const hasTex = lTex !== "flat" || dTex !== "flat";
  const lFill = lTex === "flat" ? l : "url(#tl)";
  const dFill = dTex === "flat" ? d : "url(#td)";
  const defs =
    (lTex !== "flat" ? squareTextureDefs("tl", lTex, l) : "") +
    (dTex !== "flat" ? squareTextureDefs("td", dTex, d) : "");
  const rendering = hasTex ? "" : ` shape-rendering="crispEdges"`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 800"${rendering}><defs>${defs}<g id="p"><rect width="100" height="100" fill="${lFill}"/><rect x="100" width="100" height="100" fill="${dFill}"/><rect y="100" width="100" height="100" fill="${dFill}"/><rect x="100" y="100" width="100" height="100" fill="${lFill}"/></g><g id="b"><use href="#p" x="0"/><use href="#p" x="200"/><use href="#p" x="400"/><use href="#p" x="600"/></g></defs><use href="#b" y="0"/><use href="#b" y="200"/><use href="#b" y="400"/><use href="#b" y="600"/></svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

const ACCENT_CSS_VARS = [
  "--ui-accent",
  "--ui-accent-hover",
  "--ui-accent-ink",
  "--ui-accent-soft",
  "--ui-accent-border",
  "--ui-focus-ring",
  "--mantine-color-anchor",
] as const;

const SURFACE_CSS_VARS = [
  "--ui-canvas",
  "--ui-chrome",
  "--ui-surface",
  "--ui-surface-subtle",
  "--ui-input",
  "--ui-border",
  "--ui-border-subtle",
  "--ui-ink",
  "--ui-ink-muted",
  "--ui-ink-subtle",
  "--ui-hover",
  "--ui-active",
  "--mantine-color-body",
  "--mantine-color-text",
  "--mantine-color-dimmed",
  "--mantine-color-placeholder",
  "--mantine-color-default",
  "--mantine-color-default-hover",
  "--mantine-color-default-color",
  "--mantine-color-default-border",
] as const;

const BOARD_BG_SWATCHES = [
  "#dce8f5",
  "#475a78",
  "#2f3845",
  "#1e293b",
  "#121821",
  "#0a0a0a",
  "#e6dfd3",
  "#3b4a3f",
  "#3f2e24",
  "#2d2a3e",
];

export function AccentColorSync() {
  const accent = useAtomValue(customAccentColorAtom);
  const surface = useAtomValue(customSurfaceColorAtom);
  const boardBg = useAtomValue(customBoardBgAtom);
  const { colorScheme } = useMantineColorScheme();
  const computedScheme = useComputedColorScheme("light");

  useEffect(() => {
    const root = document.documentElement;
    if (boardBg && HEX_REGEX.test(boardBg)) {
      root.style.setProperty("--ui-board-backdrop", boardBg);
    } else {
      root.style.removeProperty("--ui-board-backdrop");
    }
  }, [boardBg]);

  useEffect(() => {
    const root = document.documentElement;
    if (!accent || !HEX_REGEX.test(accent)) {
      for (const prop of ACCENT_CSS_VARS) {
        root.style.removeProperty(prop);
      }
      return;
    }

    const isDark = colorScheme === "dark";
    if (isDark) {
      const bright = mixHex(accent, "#ffffff", 0.18);
      root.style.setProperty("--ui-accent", bright);
      root.style.setProperty("--ui-accent-hover", mixHex(bright, "#ffffff", 0.16));
      root.style.setProperty("--ui-accent-ink", mixHex(accent, "#ffffff", 0.5));
      root.style.setProperty("--ui-accent-soft", hexToRgba(bright, 0.18));
      root.style.setProperty("--ui-accent-border", hexToRgba(bright, 0.44));
      root.style.setProperty("--ui-focus-ring", hexToRgba(bright, 0.3));
      root.style.setProperty("--mantine-color-anchor", mixHex(accent, "#ffffff", 0.5));
    } else {
      root.style.setProperty("--ui-accent", accent);
      root.style.setProperty("--ui-accent-hover", mixHex(accent, "#000000", 0.16));
      root.style.setProperty("--ui-accent-ink", mixHex(accent, "#000000", 0.24));
      root.style.setProperty("--ui-accent-soft", mixHex(accent, "#ffffff", 0.88));
      root.style.setProperty("--ui-accent-border", mixHex(accent, "#ffffff", 0.58));
      root.style.setProperty("--ui-focus-ring", hexToRgba(accent, 0.24));
      root.style.setProperty("--mantine-color-anchor", mixHex(accent, "#000000", 0.24));
    }
  }, [accent, colorScheme]);

  // A custom app color tints the neutral surfaces while keeping readable ink.
  // Accent stays independent so contrast is derived from the chosen base color.
  useEffect(() => {
    const root = document.documentElement;
    if (!surface || !HEX_REGEX.test(surface)) {
      for (const prop of SURFACE_CSS_VARS) {
        root.style.removeProperty(prop);
      }
      return;
    }

    const isDark = computedScheme === "dark";
    const toWhite = (weight: number) => mixHex(surface, "#ffffff", weight);
    const toBlack = (weight: number) => mixHex(surface, "#000000", weight);
    const set = (name: string, value: string) => root.style.setProperty(name, value);

    if (isDark) {
      const ink = toWhite(0.9);
      set("--ui-canvas", toBlack(0.86));
      set("--ui-chrome", toBlack(0.8));
      set("--ui-surface", toBlack(0.72));
      set("--ui-surface-subtle", toBlack(0.78));
      set("--ui-input", toBlack(0.88));
      set("--ui-border", toWhite(0.16));
      set("--ui-border-subtle", toWhite(0.09));
      set("--ui-ink", ink);
      set("--ui-ink-muted", toWhite(0.62));
      set("--ui-ink-subtle", toWhite(0.5));
      set("--ui-hover", "rgba(255, 255, 255, 0.07)");
      set("--ui-active", "rgba(255, 255, 255, 0.12)");
      set("--mantine-color-body", toBlack(0.78));
      set("--mantine-color-text", ink);
      set("--mantine-color-dimmed", toWhite(0.62));
      set("--mantine-color-placeholder", toWhite(0.5));
      set("--mantine-color-default", toBlack(0.76));
      set("--mantine-color-default-hover", toBlack(0.66));
      set("--mantine-color-default-color", ink);
      set("--mantine-color-default-border", toWhite(0.18));
    } else {
      const ink = toBlack(0.82);
      set("--ui-canvas", toWhite(0.62));
      set("--ui-chrome", toWhite(0.84));
      set("--ui-surface", toWhite(0.93));
      set("--ui-surface-subtle", toWhite(0.89));
      set("--ui-input", toWhite(0.96));
      set("--ui-border", toWhite(0.55));
      set("--ui-border-subtle", toWhite(0.72));
      set("--ui-ink", ink);
      set("--ui-ink-muted", toBlack(0.62));
      set("--ui-ink-subtle", toBlack(0.45));
      set("--ui-hover", hexToRgba(ink, 0.055));
      set("--ui-active", hexToRgba(ink, 0.1));
      set("--mantine-color-body", toWhite(0.89));
      set("--mantine-color-text", ink);
      set("--mantine-color-dimmed", toBlack(0.62));
      set("--mantine-color-placeholder", toBlack(0.45));
      set("--mantine-color-default", toWhite(0.84));
      set("--mantine-color-default-hover", toWhite(0.76));
      set("--mantine-color-default-color", ink);
      set("--mantine-color-default-border", toWhite(0.55));
    }
  }, [surface, computedScheme]);

  return null;
}

function HexColorControl({
  value,
  swatches,
  onChange,
}: {
  value: string;
  swatches: string[];
  onChange: (hex: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  const { t } = useTranslation();

  useEffect(() => {
    setDraft(value);
  }, [value]);

  return (
    <Stack gap={8}>
      <ColorPicker
        format="hex"
        value={value}
        onChange={(next) => {
          setDraft(next);
          if (HEX_REGEX.test(next)) onChange(next.toLowerCase());
        }}
        swatches={swatches}
        swatchesPerRow={6}
        fullWidth
      />
      <Group gap={6} wrap="nowrap">
        <span
          style={{
            width: 24,
            height: 24,
            borderRadius: 4,
            background: value,
            border: "1px solid var(--ui-border)",
            flex: "none",
          }}
        />
        <TextInput
          size="xs"
          value={draft}
          aria-label={t("Workbench.HexColor")}
          placeholder="#2563a8"
          style={{ flex: 1 }}
          onChange={(e) => {
            const v = e.currentTarget.value;
            setDraft(v);
            if (HEX_REGEX.test(v.trim())) onChange(v.trim().toLowerCase());
          }}
        />
      </Group>
    </Stack>
  );
}

export function BoardColorsPickerButton({
  className,
  iconClassName,
  labelClassName,
  onSelect,
}: {
  className: string;
  iconClassName: string;
  labelClassName: string;
  onSelect?: (message: string) => void;
}) {
  const [customColors, setCustomColors] = useAtom(customBoardColorsAtom);
  const [target, setTarget] = useState<"light" | "dark">("light");
  const { t } = useTranslation();

  const current = customColors ?? {
    light: DEFAULT_LIGHT_SQUARE,
    dark: DEFAULT_DARK_SQUARE,
  };
  const activeHex = current[target];

  const handleChange = (hex: string) => {
    const next = { ...current, [target]: hex };
    setCustomColors(next);
    onSelect?.(`Board ${target} square: ${hex}`);
  };

  return (
    <Popover shadow="md" width={252} position="bottom-start" offset={2}>
      <Popover.Target>
        <button type="button" className={className} title={t("Workbench.ChooseCustomSquareColors")}>
          <span
            className={iconClassName}
            style={{
              position: "relative",
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              width: 36,
              height: 36,
            }}
            aria-hidden="true"
          >
            {/* Vibrant conic color-wheel ring */}
            <span
              style={{
                width: 34,
                height: 34,
                borderRadius: "50%",
                padding: 4,
                background:
                  "conic-gradient(from 0deg, #ff4d4f, #ff9f1c, #ffd43b, #40c057, #15aabf, #3b5bdb, #9c36b5, #f06595, #ff4d4f)",
                boxShadow:
                  "0 1px 3px rgba(15, 23, 42, 0.32), inset 0 0 0 1px rgba(255,255,255,0.45)",
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              {/* Inner live 2x2 square preview */}
              <span
                style={{
                  width: 22,
                  height: 22,
                  borderRadius: "50%",
                  overflow: "hidden",
                  display: "grid",
                  gridTemplateColumns: "1fr 1fr",
                  border: "1.5px solid #ffffff",
                  boxShadow: "0 0 0 1px rgba(15,23,42,0.22)",
                }}
              >
                <span style={{ background: current.light }} />
                <span style={{ background: current.dark }} />
                <span style={{ background: current.dark }} />
                <span style={{ background: current.light }} />
              </span>
            </span>
            {/* Glossy paint-drop badge */}
            <svg
              width="14"
              height="14"
              viewBox="0 0 16 16"
              style={{
                position: "absolute",
                right: 0,
                bottom: 0,
                filter: "drop-shadow(0 1px 1.5px rgba(15,23,42,0.45))",
              }}
            >
              <path
                d="M8 1.4C6.1 4.6 3.6 7.4 3.6 10.1a4.4 4.4 0 0 0 8.8 0c0-2.7-2.5-5.5-4.4-8.7Z"
                fill="#ffffff"
                stroke="#1e293b"
                strokeWidth="1.2"
              />
              <path
                d="M8 3.1C6.6 5.5 4.8 7.8 4.8 10a3.2 3.2 0 0 0 6.4 0c0-2.2-1.8-4.5-3.2-6.9Z"
                fill={activeHex}
              />
              <ellipse
                cx="6.6"
                cy="9.2"
                rx="1"
                ry="1.8"
                fill="rgba(255,255,255,0.65)"
                transform="rotate(-18 6.6 9.2)"
              />
            </svg>
          </span>
          <span
            className={labelClassName}
            style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
          >
            {t("Workbench.CustomColors")} <IconChevronDown size={10} />
          </span>
        </button>
      </Popover.Target>
      <Popover.Dropdown p="xs">
        <Stack gap={8}>
          <Group justify="space-between" align="center">
            <Text size="xs" fw={600} c="dimmed">
              {t("Workbench.CustomBoardColors")}
            </Text>
            {customColors && (
              <Button
                variant="subtle"
                size="compact-xs"
                leftSection={<IconRotateClockwise size={12} />}
                onClick={() => {
                  setCustomColors(null);
                  onSelect?.("Board colors reset to theme");
                }}
              >
                {t("Common.Reset")}
              </Button>
            )}
          </Group>
          <SegmentedControl
            size="xs"
            fullWidth
            value={target}
            onChange={(val) => setTarget(val as "light" | "dark")}
            data={[
              {
                value: "light",
                label: (
                  <Group gap={5} justify="center" wrap="nowrap">
                    <span
                      style={{
                        width: 10,
                        height: 10,
                        borderRadius: 2,
                        background: current.light,
                        border: "1px solid var(--ui-border)",
                      }}
                    />
                    <span>{t("Common.Light")}</span>
                  </Group>
                ),
              },
              {
                value: "dark",
                label: (
                  <Group gap={5} justify="center" wrap="nowrap">
                    <span
                      style={{
                        width: 10,
                        height: 10,
                        borderRadius: 2,
                        background: current.dark,
                        border: "1px solid var(--ui-border)",
                      }}
                    />
                    <span>{t("Common.Dark")}</span>
                  </Group>
                ),
              },
            ]}
          />
          <HexColorControl
            value={activeHex}
            swatches={BOARD_COLOR_SWATCHES}
            onChange={handleChange}
          />
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}

export function BoardTexturePickerButton({
  className,
  iconClassName,
  labelClassName,
  onSelect,
}: {
  className: string;
  iconClassName: string;
  labelClassName: string;
  onSelect?: (message: string) => void;
}) {
  const [customTextures, setCustomTextures] = useAtom(customBoardTexturesAtom);
  const customColors = useAtomValue(customBoardColorsAtom);
  const [target, setTarget] = useState<"light" | "dark">("light");
  const { t } = useTranslation();

  const colors = customColors ?? {
    light: DEFAULT_LIGHT_SQUARE,
    dark: DEFAULT_DARK_SQUARE,
  };
  const current = customTextures ?? { light: "flat" as const, dark: "flat" as const };
  const activeColor = colors[target];
  const activeTexture = current[target];

  const handleSelect = (texture: BoardSquareTexture) => {
    const next = { ...current, [target]: texture };
    setCustomTextures(next.light === "flat" && next.dark === "flat" ? null : next);
    const label = BOARD_TEXTURE_OPTIONS.find((o) => o.value === texture)?.label ?? texture;
    onSelect?.(`Board ${target} square texture: ${label}`);
  };

  const lightSwatchStyle = getSquareSwatchStyle(colors.light, current.light);
  const darkSwatchStyle = getSquareSwatchStyle(colors.dark, current.dark);

  return (
    <Popover shadow="md" width={310} position="bottom-start" offset={2}>
      <Popover.Target>
        <button
          type="button"
          className={className}
          title={t("Workbench.ChooseCustomSquareTextures")}
        >
          <span
            className={iconClassName}
            style={{
              position: "relative",
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              width: 36,
              height: 36,
            }}
            aria-hidden="true"
          >
            {/* Colorful fanned material swatch cards */}
            <span
              style={{
                position: "absolute",
                left: 2,
                top: 5,
                width: 16,
                height: 24,
                borderRadius: 4,
                transform: "rotate(-18deg)",
                background: "linear-gradient(160deg, #f59e0b 0%, #b45309 48%, #78350f 100%)",
                border: "1px solid rgba(255,255,255,0.7)",
                boxShadow: "0 1px 2px rgba(15,23,42,0.3)",
              }}
            />
            <span
              style={{
                position: "absolute",
                right: 2,
                top: 5,
                width: 16,
                height: 24,
                borderRadius: 4,
                transform: "rotate(18deg)",
                background: "linear-gradient(145deg, #38bdf8 0%, #0284c7 38%, #10b981 100%)",
                border: "1px solid rgba(255,255,255,0.7)",
                boxShadow: "0 1px 2px rgba(15,23,42,0.3)",
              }}
            />
            {/* Front live 2x2 textured square swatch */}
            <span
              style={{
                position: "relative",
                display: "inline-grid",
                gridTemplateColumns: "1fr 1fr",
                width: 24,
                height: 24,
                marginTop: 5,
                borderRadius: 5,
                overflow: "hidden",
                border: "1.5px solid #ffffff",
                boxShadow: "0 2px 4px rgba(15,23,42,0.4), 0 0 0 1px rgba(15,23,42,0.28)",
              }}
            >
              <span style={lightSwatchStyle} />
              <span style={darkSwatchStyle} />
              <span style={darkSwatchStyle} />
              <span style={lightSwatchStyle} />
            </span>
            {/* Bright sparkle sheen accent */}
            <svg
              width="13"
              height="13"
              viewBox="0 0 16 16"
              style={{
                position: "absolute",
                top: 0,
                right: 1,
                filter: "drop-shadow(0 1px 1px rgba(15,23,42,0.35))",
              }}
            >
              <path
                d="M8 0.5 9.8 6.2 15.5 8 9.8 9.8 8 15.5 6.2 9.8 0.5 8 6.2 6.2Z"
                fill="#fde047"
                stroke="#b45309"
                strokeWidth="0.9"
              />
            </svg>
          </span>
          <span
            className={labelClassName}
            style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
          >
            {t("Workbench.CustomTexture")} <IconChevronDown size={10} />
          </span>
        </button>
      </Popover.Target>
      <Popover.Dropdown p="xs">
        <Stack gap={8}>
          <Group justify="space-between" align="center">
            <Text size="xs" fw={600} c="dimmed">
              {t("Workbench.CustomSquareTexture")}
            </Text>
            {customTextures && (
              <Button
                variant="subtle"
                size="compact-xs"
                leftSection={<IconRotateClockwise size={12} />}
                onClick={() => {
                  setCustomTextures(null);
                  onSelect?.("Board textures reset");
                }}
              >
                {t("Common.Reset")}
              </Button>
            )}
          </Group>
          <SegmentedControl
            size="xs"
            fullWidth
            value={target}
            onChange={(val) => setTarget(val as "light" | "dark")}
            data={[
              {
                value: "light",
                label: (
                  <Group gap={5} justify="center" wrap="nowrap">
                    <span
                      style={{
                        width: 12,
                        height: 12,
                        borderRadius: 2,
                        border: "1px solid var(--ui-border)",
                        ...lightSwatchStyle,
                      }}
                    />
                    <span>{t("Common.Light")}</span>
                  </Group>
                ),
              },
              {
                value: "dark",
                label: (
                  <Group gap={5} justify="center" wrap="nowrap">
                    <span
                      style={{
                        width: 12,
                        height: 12,
                        borderRadius: 2,
                        border: "1px solid var(--ui-border)",
                        ...darkSwatchStyle,
                      }}
                    />
                    <span>{t("Common.Dark")}</span>
                  </Group>
                ),
              },
            ]}
          />
          <SimpleGrid cols={2} spacing={6}>
            {BOARD_TEXTURE_OPTIONS.map((opt) => {
              const selected = activeTexture === opt.value;
              const swatchStyle = getSquareSwatchStyle(activeColor, opt.value);
              return (
                <UnstyledButton
                  key={opt.value}
                  onClick={() => handleSelect(opt.value)}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 8,
                    padding: 6,
                    borderRadius: 6,
                    border: selected
                      ? "1px solid var(--ui-accent-border)"
                      : "1px solid var(--ui-border)",
                    background: selected ? "var(--ui-accent-soft)" : "var(--ui-surface-subtle)",
                    color: selected ? "var(--ui-accent-ink)" : "var(--ui-ink)",
                  }}
                >
                  <span
                    style={{
                      width: 38,
                      height: 38,
                      flexShrink: 0,
                      borderRadius: 5,
                      border: "1px solid rgba(15, 23, 42, 0.3)",
                      ...swatchStyle,
                    }}
                    aria-hidden="true"
                  />
                  <Stack gap={0} style={{ minWidth: 0 }}>
                    <Text size="xs" fw={600} lh={1.2} truncate>
                      {t(TEXTURE_KEYS[opt.value])}
                    </Text>
                    <Text size="10px" c="dimmed" lh={1.2} truncate>
                      {t(`${TEXTURE_KEYS[opt.value]}.Desc`)}
                    </Text>
                  </Stack>
                </UnstyledButton>
              );
            })}
          </SimpleGrid>
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}

export function BoardBgPickerButton({
  className,
  iconClassName,
  labelClassName,
  onSelect,
}: {
  className: string;
  iconClassName: string;
  labelClassName: string;
  onSelect?: (message: string) => void;
}) {
  const [boardBg, setBoardBg] = useAtom(customBoardBgAtom);
  const { colorScheme } = useMantineColorScheme();
  const { t } = useTranslation();
  const displayHex = boardBg ?? (colorScheme === "dark" ? "#0a0a0a" : "#dce8f5");

  return (
    <Popover shadow="md" width={252} position="bottom-start" offset={2}>
      <Popover.Target>
        <button type="button" className={className} title={t("Workbench.ChooseTableColor")}>
          <span
            className={iconClassName}
            style={{
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              width: 34,
              height: 34,
            }}
            aria-hidden="true"
          >
            <span
              style={{
                width: 28,
                height: 28,
                borderRadius: 5,
                background: displayHex,
                border: "1px solid rgba(15, 23, 42, 0.35)",
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <span
                style={{
                  width: 12,
                  height: 12,
                  borderRadius: 2,
                  background: "rgba(255,255,255,0.65)",
                  border: "1px solid rgba(15,23,42,0.3)",
                }}
              />
            </span>
          </span>
          <span
            className={labelClassName}
            style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
          >
            {t("Common.Table")} <IconChevronDown size={10} />
          </span>
        </button>
      </Popover.Target>
      <Popover.Dropdown p="xs">
        <Stack gap={8}>
          <Group justify="space-between" align="center">
            <Text size="xs" fw={600} c="dimmed">
              {t("Workbench.TableBackground")}
            </Text>
            {boardBg && (
              <Button
                variant="subtle"
                size="compact-xs"
                leftSection={<IconRotateClockwise size={12} />}
                onClick={() => {
                  setBoardBg(null);
                  onSelect?.("Table background reset");
                }}
              >
                {t("Common.Reset")}
              </Button>
            )}
          </Group>
          <HexColorControl
            value={displayHex}
            swatches={BOARD_BG_SWATCHES}
            onChange={(hex) => {
              setBoardBg(hex);
              onSelect?.(`Table background: ${hex}`);
            }}
          />
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}

export function AccentColorPickerButton({
  className,
  iconClassName,
  labelClassName,
  onSelect,
}: {
  className: string;
  iconClassName: string;
  labelClassName: string;
  onSelect?: (message: string) => void;
}) {
  const [customAccent, setCustomAccent] = useAtom(customAccentColorAtom);
  const { colorScheme } = useMantineColorScheme();
  const { t } = useTranslation();
  const displayHex = customAccent ?? (colorScheme === "dark" ? "#4c93e6" : "#2563a8");

  return (
    <Popover shadow="md" width={252} position="bottom-start" offset={2}>
      <Popover.Target>
        <button type="button" className={className} title={t("Workbench.ChooseCustomAccent")}>
          <span
            className={iconClassName}
            style={{
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              width: 34,
              height: 34,
            }}
            aria-hidden="true"
          >
            <span
              style={{
                width: 26,
                height: 26,
                borderRadius: "50%",
                background: displayHex,
                border: "2px solid var(--ui-surface)",
                boxShadow: "0 0 0 1px rgba(15, 23, 42, 0.35)",
              }}
            />
          </span>
          <span
            className={labelClassName}
            style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
          >
            {t("Common.Accent")} <IconChevronDown size={10} />
          </span>
        </button>
      </Popover.Target>
      <Popover.Dropdown p="xs">
        <Stack gap={8}>
          <Group justify="space-between" align="center">
            <Text size="xs" fw={600} c="dimmed">
              {t("Settings.Appearance.AccentColor")}
            </Text>
            {customAccent && (
              <Button
                variant="subtle"
                size="compact-xs"
                leftSection={<IconRotateClockwise size={12} />}
                onClick={() => {
                  setCustomAccent(null);
                  onSelect?.("Accent color reset to Blue");
                }}
              >
                {t("Common.Reset")}
              </Button>
            )}
          </Group>
          <HexColorControl
            value={displayHex}
            swatches={ACCENT_SWATCHES}
            onChange={(hex) => {
              setCustomAccent(hex);
              onSelect?.(`Accent color: ${hex}`);
            }}
          />
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}
