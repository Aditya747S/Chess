import type { CSSProperties } from "react";
import { useEffect, useMemo, useState } from "react";
import type { BoardSquareTexture } from "@/state/atoms";

export const BITMAP_TEXTURE_PATHS: Partial<Record<BoardSquareTexture, string>> = {
  wood: "/board-textures/wood.png",
  marble: "/board-textures/marble.png",
  leather: "/board-textures/leather.png",
  metallic: "/board-textures/metallic.png",
  linen: "/board-textures/linen.png",
};

interface GrainData {
  width: number;
  height: number;
  /** Normalized grain values centered around 0 in range [-1, 1]. */
  deltas: Float32Array;
}

const rawGrainMap = new Map<BoardSquareTexture, GrainData>();
const rawGrainLoading = new Map<BoardSquareTexture, Promise<GrainData | null>>();

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  const n = Number.parseInt(clean, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function rgbToHex(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    "#" +
    [clamp(r), clamp(g), clamp(b)]
      .map((c) => c.toString(16).padStart(2, "0"))
      .join("")
  );
}

function mixHex(a: string, b: string, weightB: number): string {
  const [r1, g1, b1] = hexToRgb(a);
  const [r2, g2, b2] = hexToRgb(b);
  const w = Math.max(0, Math.min(1, weightB));
  return rgbToHex(r1 * (1 - w) + r2 * w, g1 * (1 - w) + g2 * w, b1 * (1 - w) + b2 * w);
}

function desaturateHex(hex: string, amount: number): string {
  const [r, g, b] = hexToRgb(hex);
  const lum = 0.299 * r + 0.587 * g + 0.114 * b;
  const a = Math.max(0, Math.min(1, amount));
  return rgbToHex(r + (lum - r) * a, g + (lum - g) * a, b + (lum - b) * a);
}

function getLuminance01(hex: string): number {
  const [r, g, b] = hexToRgb(hex);
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255;
}

function isLightHex(hex: string): boolean {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.45;
}

/**
 * Loads the raw grayscale grain mask (not a colored board) so we can
 * dynamically tint it onto ANY user-selected RGB color in real time.
 */
function loadGrainData(texture: BoardSquareTexture): Promise<GrainData | null> {
  const path = BITMAP_TEXTURE_PATHS[texture];
  if (!path) return Promise.resolve(null);
  const existing = rawGrainMap.get(texture);
  if (existing) return Promise.resolve(existing);
  const inflight = rawGrainLoading.get(texture);
  if (inflight) return inflight;

  const promise = new Promise<GrainData | null>((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      const size = 100;
      const canvas = document.createElement("canvas");
      canvas.width = size;
      canvas.height = size;
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        rawGrainLoading.delete(texture);
        resolve(null);
        return;
      }
      ctx.drawImage(img, 0, 0, size, size);
      const { data } = ctx.getImageData(0, 0, size, size);
      const deltas = new Float32Array(size * size);
      for (let i = 0; i < size * size; i++) {
        deltas[i] = (data[i * 4] - 128) / 128;
      }
      const grain: GrainData = { width: size, height: size, deltas };
      rawGrainMap.set(texture, grain);
      rawGrainLoading.delete(texture);
      resolve(grain);
    };
    img.onerror = () => {
      rawGrainLoading.delete(texture);
      resolve(null);
    };
    img.src = path;
  });

  rawGrainLoading.set(texture, promise);
  return promise;
}

/**
 * Dynamically tints a square's raw grain mask onto the exact base RGB color.
 * Works across the full luminance range (including pure white & pure black),
 * unlike CSS `overlay` blend mode which collapses on extremes.
 */
function applyDynamicGrain(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  baseHex: string,
  texture: BoardSquareTexture,
  grain: GrainData,
  col: number,
  row: number,
) {
  const [br, bg, bb] = hexToRgb(baseHex);
  const lum = getLuminance01(baseHex);

  const imgData = ctx.getImageData(x, y, size, size);
  const pixels = imgData.data;

  const strength =
    texture === "wood"
      ? 58
      : texture === "marble"
        ? 62
        : texture === "leather"
          ? 52
          : texture === "metallic"
            ? 46
            : 34;

  // Deterministic orientation so adjacent squares look naturally varied
  const hash = (col * 7 + row * 13) % 8;
  const flipX = Boolean(hash & 1);
  const flipY = Boolean(hash & 2);
  const rot90 =
    texture === "marble" || texture === "leather"
      ? Boolean(hash & 4)
      : texture === "metallic"
        ? (col + row) % 2 === 1
        : false;

  const gw = grain.width;
  const gh = grain.height;
  const deltas = grain.deltas;

  // Bias highlights vs shadows when near pure black or pure white
  const lightScale = lum > 0.78 ? 0.45 : lum < 0.22 ? 1.35 : 1.0;
  const darkScale = lum > 0.78 ? 1.25 : lum < 0.22 ? 0.45 : 1.0;

  for (let py = 0; py < size; py++) {
    for (let px = 0; px < size; px++) {
      let sx = rot90 ? py : px;
      let sy = rot90 ? px : py;
      if (flipX) sx = size - 1 - sx;
      if (flipY) sy = size - 1 - sy;

      const gx = Math.min(gw - 1, Math.floor((sx * gw) / size));
      const gy = Math.min(gh - 1, Math.floor((sy * gh) / size));
      const d = deltas[gy * gw + gx];
      const delta = d * strength * (d >= 0 ? lightScale : darkScale);

      const idx = (py * size + px) * 4;
      if (texture === "metallic") {
        // Blend grain gently over the already-drawn metallic sheen gradient
        pixels[idx] = Math.max(0, Math.min(255, pixels[idx] + delta * 0.75));
        pixels[idx + 1] = Math.max(0, Math.min(255, pixels[idx + 1] + delta * 0.75));
        pixels[idx + 2] = Math.max(0, Math.min(255, pixels[idx + 2] + delta * 0.78));
      } else {
        pixels[idx] = Math.max(0, Math.min(255, br + delta));
        pixels[idx + 1] = Math.max(0, Math.min(255, bg + delta));
        pixels[idx + 2] = Math.max(0, Math.min(255, bb + delta));
      }
      pixels[idx + 3] = 255;
    }
  }

  ctx.putImageData(imgData, x, y);
}

function drawTexturedSquare(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  hex: string,
  texture: BoardSquareTexture,
  grain: GrainData | null,
  col: number,
  row: number,
) {
  const light = isLightHex(hex);
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, size, size);
  ctx.clip();

  if (texture === "dull") {
    const dull = mixHex(desaturateHex(hex, 0.54), light ? "#c6c1b9" : "#5e6268", 0.2);
    const shade = mixHex(dull, "#1f2226", 0.14);
    const grad = ctx.createRadialGradient(
      x + size * 0.5,
      y + size * 0.45,
      size * 0.08,
      x + size * 0.5,
      y + size * 0.5,
      size * 0.78,
    );
    grad.addColorStop(0, dull);
    grad.addColorStop(1, shade);
    ctx.fillStyle = grad;
    ctx.fillRect(x, y, size, size);
    ctx.fillStyle = "rgba(0,0,0,0.035)";
    for (let i = 0; i < 48; i++) {
      const gx = ((col * 37 + row * 53 + i * 79) % size) + x;
      const gy = ((col * 71 + row * 29 + i * 43) % size) + y;
      ctx.fillRect(gx, gy, 2, 2);
    }
    ctx.restore();
    return;
  }

  if (texture === "metallic") {
    const dark = mixHex(hex, "#141d2b", light ? 0.24 : 0.34);
    const bright = mixHex(hex, "#f8fbff", light ? 0.88 : 0.72);
    const mid = mixHex(hex, "#ffffff", light ? 0.42 : 0.32);
    const sheen = ctx.createLinearGradient(x, y, x + size, y + size);
    sheen.addColorStop(0, dark);
    sheen.addColorStop(0.2, hex);
    sheen.addColorStop(0.38, bright);
    sheen.addColorStop(0.5, mid);
    sheen.addColorStop(0.68, dark);
    sheen.addColorStop(0.92, bright);
    sheen.addColorStop(1, dark);
    ctx.fillStyle = sheen;
    ctx.fillRect(x, y, size, size);

    if (grain) {
      applyDynamicGrain(ctx, x, y, size, hex, texture, grain, col, row);
    }

    // Crisp metallic bevel
    ctx.strokeStyle = light ? "rgba(255,255,255,0.62)" : "rgba(255,255,255,0.34)";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(x + 1, y + size - 1);
    ctx.lineTo(x + 1, y + 1);
    ctx.lineTo(x + size - 1, y + 1);
    ctx.stroke();

    ctx.strokeStyle = "rgba(0,0,0,0.28)";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(x + size - 1, y + 1);
    ctx.lineTo(x + size - 1, y + size - 1);
    ctx.lineTo(x + 1, y + size - 1);
    ctx.stroke();
    ctx.restore();
    return;
  }

  if (texture === "glossy") {
    const top = mixHex(hex, "#ffffff", light ? 0.54 : 0.38);
    const bot = mixHex(hex, "#0b1018", 0.26);
    const bg = ctx.createLinearGradient(x, y, x, y + size);
    bg.addColorStop(0, top);
    bg.addColorStop(0.5, hex);
    bg.addColorStop(1, bot);
    ctx.fillStyle = bg;
    ctx.fillRect(x, y, size, size);

    const shine = ctx.createLinearGradient(x, y, x, y + size * 0.52);
    shine.addColorStop(0, `rgba(255,255,255,${light ? 0.65 : 0.44})`);
    shine.addColorStop(1, "rgba(255,255,255,0.04)");
    ctx.fillStyle = shine;
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(x + size, y);
    ctx.lineTo(x + size, y + size * 0.42);
    ctx.quadraticCurveTo(x + size * 0.5, y + size * 0.54, x, y + size * 0.42);
    ctx.closePath();
    ctx.fill();

    ctx.strokeStyle = light ? "rgba(255,255,255,0.55)" : "rgba(255,255,255,0.28)";
    ctx.lineWidth = 1.5;
    ctx.strokeRect(x + 0.75, y + 0.75, size - 1.5, size - 1.5);
    ctx.restore();
    return;
  }

  // Flat or dynamic bitmap-textured square (wood, marble, leather, linen)
  ctx.fillStyle = hex;
  ctx.fillRect(x, y, size, size);

  if (grain && texture !== "flat") {
    applyDynamicGrain(ctx, x, y, size, hex, texture, grain, col, row);

    if (texture === "marble") {
      const sheen = ctx.createLinearGradient(x, y, x + size, y + size);
      sheen.addColorStop(0, "rgba(255,255,255,0.16)");
      sheen.addColorStop(0.5, "rgba(255,255,255,0)");
      sheen.addColorStop(1, "rgba(0,0,0,0.09)");
      ctx.fillStyle = sheen;
      ctx.fillRect(x, y, size, size);
      ctx.strokeStyle = light ? "rgba(255,255,255,0.28)" : "rgba(255,255,255,0.14)";
      ctx.lineWidth = 1;
      ctx.strokeRect(x + 0.5, y + 0.5, size - 1, size - 1);
    } else if (texture === "leather") {
      const vig = ctx.createRadialGradient(
        x + size * 0.5,
        y + size * 0.5,
        size * 0.2,
        x + size * 0.5,
        y + size * 0.5,
        size * 0.72,
      );
      vig.addColorStop(0, "rgba(255,255,255,0.04)");
      vig.addColorStop(1, "rgba(0,0,0,0.16)");
      ctx.fillStyle = vig;
      ctx.fillRect(x, y, size, size);
    } else if (texture === "wood") {
      ctx.strokeStyle = "rgba(0,0,0,0.11)";
      ctx.lineWidth = 1;
      ctx.strokeRect(x + 0.5, y + 0.5, size - 1, size - 1);
    }
  }

  ctx.restore();
}

export function renderDynamicBoardDataUrl(
  lightHex: string,
  darkHex: string,
  lightTex: BoardSquareTexture,
  darkTex: BoardSquareTexture,
): string {
  if (typeof document === "undefined") return "";
  const boardSize = 800;
  const sq = boardSize / 8;
  const canvas = document.createElement("canvas");
  canvas.width = boardSize;
  canvas.height = boardSize;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";

  const lightGrain = rawGrainMap.get(lightTex) ?? null;
  const darkGrain = rawGrainMap.get(darkTex) ?? null;

  for (let row = 0; row < 8; row++) {
    for (let col = 0; col < 8; col++) {
      const isLight = (row + col) % 2 === 0;
      drawTexturedSquare(
        ctx,
        col * sq,
        row * sq,
        sq,
        isLight ? lightHex : darkHex,
        isLight ? lightTex : darkTex,
        isLight ? lightGrain : darkGrain,
        col,
        row,
      );
    }
  }

  return canvas.toDataURL("image/png");
}

/**
 * Generates live WYSIWYG swatch style using the exact same dynamic grain math
 * so popover previews match any selected light/dark color across the full spectrum.
 */
export function getSquareSwatchStyle(hex: string, texture: BoardSquareTexture): CSSProperties {
  const light = isLightHex(hex);
  const bitmap = BITMAP_TEXTURE_PATHS[texture];

  switch (texture) {
    case "metallic": {
      const dark = mixHex(hex, "#141d2b", light ? 0.24 : 0.34);
      const bright = mixHex(hex, "#f8fbff", light ? 0.88 : 0.72);
      const mid = mixHex(hex, "#ffffff", light ? 0.42 : 0.32);
      return {
        backgroundColor: hex,
        backgroundImage: `url("${bitmap}"), linear-gradient(135deg, ${dark} 0%, ${hex} 20%, ${bright} 38%, ${mid} 50%, ${dark} 68%, ${bright} 92%, ${dark} 100%)`,
        backgroundSize: "cover, cover",
        backgroundBlendMode: "soft-light, normal",
        boxShadow: `inset 1px 1px 0 ${light ? "rgba(255,255,255,0.65)" : "rgba(255,255,255,0.34)"}, inset -1px -1px 0 rgba(0,0,0,0.28)`,
      };
    }
    case "glossy": {
      const top = mixHex(hex, "#ffffff", light ? 0.54 : 0.38);
      const bot = mixHex(hex, "#0b1018", 0.26);
      return {
        backgroundColor: hex,
        backgroundImage: `linear-gradient(180deg, rgba(255,255,255,${light ? 0.65 : 0.44}) 0%, rgba(255,255,255,0.08) 46%, rgba(255,255,255,0) 47%), linear-gradient(180deg, ${top} 0%, ${hex} 50%, ${bot} 100%)`,
        boxShadow: `inset 1px 1px 0 ${light ? "rgba(255,255,255,0.6)" : "rgba(255,255,255,0.28)"}, inset -1px -1px 0 rgba(0,0,0,0.2)`,
      };
    }
    case "dull": {
      const dull = mixHex(desaturateHex(hex, 0.54), light ? "#c6c1b9" : "#5e6268", 0.2);
      const shade = mixHex(dull, "#1f2226", 0.14);
      return {
        backgroundColor: dull,
        backgroundImage: `radial-gradient(circle at 50% 45%, ${dull} 0%, ${shade} 100%)`,
        filter: "contrast(0.92)",
      };
    }
    case "wood":
    case "marble":
    case "leather":
    case "linen":
      return {
        backgroundColor: hex,
        backgroundImage: `url("${bitmap}")`,
        backgroundSize: "cover",
        backgroundBlendMode: "luminosity",
        boxShadow: "inset 0 0 0 1px rgba(0,0,0,0.12)",
      };
    case "flat":
    default:
      return { backgroundColor: hex };
  }
}

/**
 * Dynamically renders the board image whenever the user changes light/dark color
 * or texture — no precached board images are kept.
 */
export function useTexturedBoardImageUrl(
  lightHex: string,
  darkHex: string,
  textures: { light: BoardSquareTexture; dark: BoardSquareTexture } | null,
  enabled: boolean,
): string | null {
  const lightTex = textures?.light ?? "flat";
  const darkTex = textures?.dark ?? "flat";
  const [grainVersion, setGrainVersion] = useState(0);

  useEffect(() => {
    if (!enabled) return;
    const needed = [lightTex, darkTex].filter(
      (t) => BITMAP_TEXTURE_PATHS[t] && !rawGrainMap.has(t),
    );
    if (needed.length === 0) return;

    let cancelled = false;
    Promise.all(needed.map((t) => loadGrainData(t))).then(() => {
      if (!cancelled) setGrainVersion((v) => v + 1);
    });
    return () => {
      cancelled = true;
    };
  }, [enabled, lightTex, darkTex]);

  return useMemo(() => {
    if (!enabled) return null;
    // Reference grainVersion so newly loaded grain masks trigger an immediate re-render
    void grainVersion;
    return renderDynamicBoardDataUrl(lightHex, darkHex, lightTex, darkTex);
  }, [enabled, lightHex, darkHex, lightTex, darkTex, grainVersion]);
}
