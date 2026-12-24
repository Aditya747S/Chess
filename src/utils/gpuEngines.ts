import { invoke } from "@tauri-apps/api/core";
import { atom } from "jotai";
import useSWRImmutable from "swr/immutable";

export type GpuCapability = { hasGpu: boolean; nvidia: boolean; metal: boolean };

export function engineGpuVariant(id: string): "cpu" | "gpu" | null {
  if (id.endsWith("-gpu")) return "gpu";
  if (id.endsWith("-cpu")) return "cpu";
  return null;
}

export function pairedGpuEngineId(id: string): string | null {
  if (id.endsWith("-gpu")) return `${id.slice(0, -4)}-cpu`;
  if (id.endsWith("-cpu")) return `${id.slice(0, -4)}-gpu`;
  return null;
}

/** Hide the non-matching CPU/GPU variant when its pair exists. */
export function filterEnginesByGpu<T extends { id: string }>(
  engines: T[],
  capability: GpuCapability | null | undefined,
): T[] {
  const ids = new Set(engines.map((e) => e.id));
  return engines.filter((engine) => {
    const variant = engineGpuVariant(engine.id);
    if (!variant) return true;
    const pair = pairedGpuEngineId(engine.id);
    if (!pair || !ids.has(pair)) return true; // no pair => don't hide
    // Before detection completes, prefer CPU to avoid launching a GPU-only build.
    if (!capability) return variant === "cpu";
    return capability.hasGpu ? variant === "gpu" : variant === "cpu";
  });
}

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function detectGpuCapability(): Promise<GpuCapability> {
  if (!IS_TAURI) return { hasGpu: false, nvidia: false, metal: false };
  try {
    const raw = await invoke<{ has_gpu?: boolean; nvidia?: boolean; metal?: boolean; hasGpu?: boolean }>(
      "detect_gpu_capability",
    );
    return {
      hasGpu: raw.hasGpu ?? raw.has_gpu ?? false,
      nvidia: raw.nvidia ?? false,
      metal: raw.metal ?? false,
    };
  } catch {
    // Safe default: prefer CPU variants when detection fails.
    return { hasGpu: false, nvidia: false, metal: false };
  }
}

export const gpuCapabilityAtom = atom<GpuCapability | null>(null);
gpuCapabilityAtom.onMount = (set) => {
  void detectGpuCapability().then(set);
};

export function useGpuCapability() {
  const { data } = useSWRImmutable("gpu-capability", detectGpuCapability);
  return data ?? null;
}
