import type { FlagProps } from "mantine-flagpack";
import type { ComponentType } from "react";
import { useEffect, useState } from "react";
import "mantine-flagpack/styles.css";

type FlagPack = Record<string, ComponentType<FlagProps> | undefined>;

let pack: FlagPack | undefined;
let loading: Promise<FlagPack> | undefined;

function loadFlags(): Promise<FlagPack> {
  loading ??= import("mantine-flagpack").then((flags) => (pack = flags as unknown as FlagPack));
  return loading;
}

/**
 * Renders a country flag by ISO code. The flag pack is ~1MB of SVG components,
 * so it is loaded on demand instead of at startup.
 */
export function CountryFlag({ code, ...props }: FlagProps & { code?: string }) {
  const [flags, setFlags] = useState(pack);

  useEffect(() => {
    if (!code || flags) return;
    let alive = true;
    loadFlags().then((loaded) => {
      if (alive) setFlags(loaded);
    });
    return () => {
      alive = false;
    };
  }, [code, flags]);

  const Flag = code ? flags?.[`${code}Flag`] : undefined;
  return Flag ? <Flag {...props} /> : null;
}
