import type { Engine, LocalEngine } from "./engines";
import type { VariantKey } from "./variants";

/** A platform with an engine binary shipped for it. */
export type EngineOS = "linux" | "windows" | "darwin";

export const ENGINE_OSES: readonly EngineOS[] = ["linux", "windows", "darwin"];

export type EngineBinary = {
  /** Folder shipped under resources/engines/<os>/. */
  dir: string;
  /** Binary path relative to that folder. */
  binary: string;
};

export type EngineStrengthOption = {
  /** UCI option name exactly as the engine reports it. */
  option: string;
  min: number;
  max: number;
};

export type EngineCatalogEntry = {
  id: string;
  name: string;
  /** Representative playing strength, used for matchmaking and the ladder. */
  rating: number;
  /** Honest strength range: the tunable range where known, else rating +/- 100. */
  eloBand: { min: number; max: number };
  /** UCI Elo option, when the engine exposes one. */
  uciElo?: EngineStrengthOption;
  /** Skill option, when the engine exposes one. */
  skill?: EngineStrengthOption;
  /** "standard" always; other variants only when the engine supports them. */
  variants: VariantKey[];
  platforms: Partial<Record<EngineOS, EngineBinary>>;
};

export const ENGINE_CATALOG: readonly EngineCatalogEntry[] = [

  {
    id: "alaric",
    name: "Alaric",
    rating: 2662,
    eloBand: { min: 2562, max: 2762 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "alaric", binary: "Alaric707.exe" },
    },
  },
  {
    id: "amoeba",
    name: "Amoeba",
    rating: 2911,
    eloBand: { min: 2811, max: 3011 },
    variants: ["standard"],
    platforms: { linux: { dir: "amoeba", binary: "Amoeba-2.6" } },
  },
  {
    id: "amyan",
    name: "Amyan",
    rating: 2575,
    eloBand: { min: 2475, max: 2675 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "amyan", binary: "amyan.exe" },
    },
  },
  {
    id: "andscacs",
    name: "Andscacs",
    rating: 3264,
    eloBand: { min: 3164, max: 3364 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "andscacs", binary: "Andscacs-0.95" },
      windows: { dir: "andscacs", binary: "andscacs_32_no_popcnt.exe" },
    },
  },
  {
    id: "arhanpassant",
    name: "ArhanPassant",
    rating: 3500,
    eloBand: { min: 3400, max: 3600 },
    variants: ["standard", "chess960"],
    platforms: {
      linux: { dir: "arhanpassant", binary: "arhanpassant-linux-x86_64-avx2" },
      windows: { dir: "arhanpassant", binary: "arhanpassant-windows-x86_64-avx2.exe" },
    },
  },
  {
    id: "arminius",
    name: "Arminius",
    rating: 2662,
    eloBand: { min: 2562, max: 2762 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "arminius", binary: "Arminius2017-01-01-32Bit.exe" },
    },
  },
  {
    id: "asymptote",
    name: "Asymptote",
    rating: 2909,
    eloBand: { min: 2809, max: 3009 },
    variants: ["standard"],
    platforms: { linux: { dir: "asymptote", binary: "Asymptote-0.8" } },
  },
  {
    id: "beef",
    name: "Beef",
    rating: 3097,
    eloBand: { min: 2997, max: 3197 },
    variants: ["standard"],
    platforms: { linux: { dir: "beef", binary: "Beef-0.36" } },
  },
  {
    id: "bikjump",
    name: "Bikjump",
    rating: 2061,
    eloBand: { min: 1961, max: 2161 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "bikjump", binary: "bikjump.exe" },
    },
  },
  {
    id: "cassandre",
    name: "Cassandre",
    rating: 1140,
    eloBand: { min: 1040, max: 1240 },
    variants: ["standard"],
    platforms: { linux: { dir: "cassandre", binary: "Cassandre-0.24" } },
  },
  {
    id: "cdrill",
    name: "CDrill 1800",
    rating: 1800,
    eloBand: { min: 1700, max: 1900 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "cdrill", binary: "CDrill_1800_Build_4.exe" },
    },
  },
  {
    id: "cdrill2000",
    name: "CDrill 2000",
    rating: 2000,
    eloBand: { min: 1900, max: 2100 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "cdrill2000", binary: "cdrill_2000.exe" },
    },
  },
  {
    id: "cheng",
    name: "Cheng",
    rating: 2750,
    eloBand: { min: 800, max: 2850 },
    uciElo: { option: "UCI_Elo", min: 800, max: 2500 },
    variants: ["standard", "chess960"],
    platforms: {
      linux: { dir: "cheng", binary: "Cheng-4.40" },
      windows: { dir: "cheng", binary: "cheng4_x64.exe" },
    },
  },
  {
    id: "chispa",
    name: "Chispa",
    rating: 2227,
    eloBand: { min: 2127, max: 2327 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "chispa", binary: "chispa403-blend.exe" },
    },
  },
  {
    id: "cinnamon",
    name: "Cinnamon",
    rating: 1930,
    eloBand: { min: 1830, max: 2030 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "cinnamon", binary: "Cinnamon-1.2b" },
      windows: { dir: "cinnamon", binary: "cinnamon_1.2c-generic.exe" },
    },
  },
  {
    id: "clarabit",
    name: "Clarabit",
    rating: 2058,
    eloBand: { min: 1958, max: 2158 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "clarabit", binary: "Clarabit-1.00" },
      windows: { dir: "clarabit", binary: "clarabit_100_x32_win.exe" },
    },
  },
  {
    id: "counter",
    name: "Counter",
    rating: 2963,
    eloBand: { min: 2863, max: 3063 },
    variants: ["standard"],
    platforms: { linux: { dir: "counter", binary: "Counter-3.7" } },
  },
  {
    id: "critter",
    name: "Critter",
    rating: 3091,
    eloBand: { min: 2991, max: 3191 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "critter", binary: "Critter-1.6a" },
      windows: { dir: "critter", binary: "Critter_1.6a_32bit.exe" },
    },
  },
  {
    id: "ct800",
    name: "CT800",
    rating: 2600,
    eloBand: { min: 1000, max: 2700 },
    uciElo: { option: "UCI_Elo", min: 1000, max: 2550 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "ct800", binary: "CT800_V1.46" },
      windows: { dir: "ct800", binary: "CT800_V1.46_x64.exe" },
    },
  },
  {
    id: "cyrano",
    name: "Cyrano",
    rating: 2647,
    eloBand: { min: 2547, max: 2747 },
    variants: ["standard"],
    platforms: { windows: { dir: "cyrano", binary: "Cyrano.exe" } },
  },
  {
    id: "daydreamer",
    name: "Daydreamer",
    rating: 2670,
    eloBand: { min: 2570, max: 2770 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "daydreamer", binary: "Daydreamer-1.75" },
      windows: { dir: "daydreamer", binary: "Windows/32 bit/daydreamer-175-32-ja.exe" },
    },
  },
  {
    id: "delfi",
    name: "Delfi",
    rating: 2695,
    eloBand: { min: 2595, max: 2795 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "delfi", binary: "Delfi.exe" },
    },
  },
  {
    id: "delocto",
    name: "Delocto",
    rating: 2625,
    eloBand: { min: 2525, max: 2725 },
    variants: ["standard"],
    platforms: { linux: { dir: "delocto", binary: "Delocto-0.61n" } },
  },
  {
    id: "demolito",
    name: "Demolito",
    rating: 2627,
    eloBand: { min: 2527, max: 2727 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "demolito", binary: "demolito_32bit_old.exe" },
    },
  },
  {
    id: "discocheck",
    name: "DiscoCheck",
    rating: 2700,
    eloBand: { min: 2600, max: 2800 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "discocheck", binary: "Discocheck-5.2.1" },
      windows: { dir: "discocheck", binary: "DiscoCheck.exe" },
    },
  },
  {
    id: "dragontooth",
    name: "Dragontooth",
    rating: 1225,
    eloBand: { min: 1125, max: 1325 },
    variants: ["standard"],
    platforms: { linux: { dir: "dragontooth", binary: "Dragontooth-0.2" } },
  },
  {
    id: "drofa",
    name: "Drofa",
    rating: 2642,
    eloBand: { min: 2542, max: 2742 },
    variants: ["standard"],
    platforms: { linux: { dir: "drofa", binary: "Drofa-3.3.0" } },
  },
  {
    id: "eguzki",
    name: "Eguzki",
    rating: 1500,
    eloBand: { min: 1000, max: 2700 },
    uciElo: { option: "UCI_Elo", min: 1000, max: 2700 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "eguzki", binary: "eguzki" },
      windows: { dir: "eguzki", binary: "eguzki.exe" },
    },
  },
  {
    id: "eguzkilore",
    name: "Eguzkilore",
    rating: 1000,
    eloBand: { min: 900, max: 1100 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "eguzkilore", binary: "eguzkilore" },
      windows: { dir: "eguzkilore", binary: "eguzkilore.exe" },
    },
  },
  {
    id: "ethereal",
    name: "Ethereal",
    rating: 3392,
    eloBand: { min: 3292, max: 3492 },
    variants: ["standard", "chess960"],
    platforms: { linux: { dir: "ethereal", binary: "Ethereal-12.75" } },
  },
  {
    id: "fruit",
    name: "Fruit",
    rating: 2784,
    eloBand: { min: 2684, max: 2884 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "fruit", binary: "Fruit-2.1" },
      windows: { dir: "fruit", binary: "Fruit-2-3-1.exe" },
    },
  },
  {
    id: "gaia",
    name: "Gaïa",
    rating: 2378,
    eloBand: { min: 2278, max: 2478 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "gaia", binary: "gaia32.exe" },
    },
  },
  {
    id: "gambitfruit",
    name: "Gambit Fruit",
    rating: 2750,
    eloBand: { min: 2650, max: 2850 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "gambitfruit", binary: "gfruit" },
      windows: { dir: "gambitfruit", binary: "gfruit.exe" },
    },
  },
  {
    id: "garbochess",
    name: "GarboChess",
    rating: 2526,
    eloBand: { min: 2426, max: 2626 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "garbochess", binary: "GarboChess2-32.exe" },
    },
  },
  {
    id: "gaviota",
    name: "Gaviota",
    rating: 2950,
    eloBand: { min: 2850, max: 3050 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "gaviota", binary: "Gaviota-0.84" },
      windows: { dir: "gaviota", binary: "gaviota-1.0-win32.exe" },
    },
  },
  {
    id: "glaurung",
    name: "Glaurung",
    rating: 2765,
    eloBand: { min: 2665, max: 2865 },
    variants: ["standard", "chess960"],
    platforms: {
      linux: { dir: "glaurung", binary: "Glaurung-2.2" },
      windows: { dir: "glaurung", binary: "Windows/glaurung-w64.exe" },
    },
  },
  {
    id: "goldfish",
    name: "Goldfish",
    rating: 2050,
    eloBand: { min: 1950, max: 2150 },
    variants: ["standard"],
    platforms: { linux: { dir: "goldfish", binary: "Goldfish-1.13.0" } },
  },
  {
    id: "greko",
    name: "Greko",
    rating: 2508,
    eloBand: { min: 2408, max: 2608 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "greko", binary: "GreKo-2020.03" },
      windows: { dir: "greko", binary: "GreKo.exe" },
    },
  },
  {
    id: "greko98",
    name: "Greko 98",
    rating: 2500,
    eloBand: { min: 2400, max: 2600 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "greko98", binary: "GreKo98a" },
      windows: { dir: "greko98", binary: "Greko98a.exe" },
    },
  },
  {
    id: "gull",
    name: "Gull",
    rating: 3125,
    eloBand: { min: 3025, max: 3225 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "gull", binary: "Gull 3 w32 XP.exe" },
    },
  },
  {
    id: "gunborg",
    name: "Gunborg",
    rating: 2086,
    eloBand: { min: 1986, max: 2186 },
    variants: ["standard"],
    platforms: { linux: { dir: "gunborg", binary: "Gunborg-1.35" } },
  },
  {
    id: "hactar",
    name: "Hactar",
    rating: 1421,
    eloBand: { min: 1321, max: 1521 },
    variants: ["standard"],
    platforms: { linux: { dir: "hactar", binary: "Hactar-0.9.0" } },
  },
  {
    id: "hamsters",
    name: "Hamsters",
    rating: 2487,
    eloBand: { min: 2387, max: 2587 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "hamsters", binary: "Hamsters.exe" },
    },
  },
  {
    id: "hannibal",
    name: "Hannibal",
    rating: 3000,
    eloBand: { min: 2900, max: 3100 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "hannibal", binary: "Hannibal1.4bx32.exe" },
    },
  },
  {
    id: "igel",
    name: "Igel",
    rating: 3402,
    eloBand: { min: 3302, max: 3502 },
    skill: { option: "Skill Level", min: 0, max: 20 },
    variants: ["standard"],
    platforms: { linux: { dir: "igel", binary: "Igel-3.0.10" } },
  },
  {
    id: "irina",
    name: "Irina",
    rating: 1600,
    eloBand: { min: 1500, max: 1700 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "irina", binary: "irina" },
      windows: { dir: "irina", binary: "irina.exe" },
    },
  },
  {
    id: "k2",
    name: "K2",
    rating: 2704,
    eloBand: { min: 2604, max: 2804 },
    variants: ["standard"],
    platforms: { linux: { dir: "k2", binary: "K2-0.99" } },
  },
  {
    id: "k30",
    name: "K30",
    rating: 2400,
    eloBand: { min: 0, max: 2500 },
    uciElo: { option: "UCI_Elo", min: 0, max: 2000 },
    variants: ["standard"],
    platforms: { linux: { dir: "k30", binary: "k30" }, windows: { dir: "k30", binary: "k30.exe" } },
  },
  {
    id: "laser",
    name: "Laser",
    rating: 3227,
    eloBand: { min: 3127, max: 3327 },
    variants: ["standard"],
    platforms: { linux: { dir: "laser", binary: "Laser-1.17" } },
  },
  {
    id: "lc0-gpu",
    name: "Leela Chess Zero (GPU)",
    rating: 3332,
    eloBand: { min: 3232, max: 3432 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "lc0-gpu", binary: "lc0" },
      windows: { dir: "lc0-gpu", binary: "lc0.exe" },
      darwin: { dir: "lc0-gpu", binary: "lc0" },
    },
  },
  {
    id: "lc0-cpu",
    name: "Leela Chess Zero (CPU)",
    rating: 3332,
    eloBand: { min: 3232, max: 3432 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "lc0-cpu", binary: "lc0" },
      windows: { dir: "lc0-cpu", binary: "lc0.exe" },
      darwin: { dir: "lc0-cpu", binary: "lc0" },
    },
  },
  {
    id: "lime",
    name: "Lime",
    rating: 2131,
    eloBand: { min: 2031, max: 2231 },
    variants: ["standard"],
    platforms: { windows: { dir: "lime", binary: "Lime_v66.exe" } },
  },
  {
    id: "maia",
    name: "Maia",
    rating: 1800,
    eloBand: { min: 1100, max: 2200 },
    variants: ["standard", "chess960"],
    platforms: {
      linux: { dir: "maia", binary: "Lc0-0.27.0" },
      windows: { dir: "maia", binary: "lc0.exe" },
    },
  },
  {
    id: "marvin",
    name: "Marvin",
    rating: 3112,
    eloBand: { min: 3012, max: 3212 },
    variants: ["standard"],
    platforms: { linux: { dir: "marvin", binary: "Marvin-5.0.0" } },
  },
  {
    id: "monarch",
    name: "Monarch",
    rating: 1985,
    eloBand: { min: 1885, max: 2085 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "monarch", binary: "Monarch(v1.7).exe" },
    },
  },
  {
    id: "monochrome",
    name: "Monochrome",
    rating: 1601,
    eloBand: { min: 1501, max: 1701 },
    variants: ["standard"],
    platforms: { linux: { dir: "monochrome", binary: "Monochrome" } },
  },
  {
    id: "monolith",
    name: "Monolith",
    rating: 3003,
    eloBand: { min: 2903, max: 3103 },
    variants: ["standard", "chess960"],
    platforms: { linux: { dir: "monolith", binary: "Monolith-2.01" } },
  },
  {
    id: "paladin",
    name: "Paladin",
    rating: 2254,
    eloBand: { min: 2154, max: 2354 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "paladin", binary: "Paladin_32bits_old.exe" },
    },
  },
  {
    id: "patricia",
    name: "Patricia",
    rating: 3500,
    eloBand: { min: 500, max: 3600 },
    uciElo: { option: "UCI_Elo", min: 500, max: 3001 },
    skill: { option: "Skill_Level", min: 1, max: 21 },
    variants: ["standard", "chess960"],
    platforms: {
      linux: { dir: "patricia", binary: "patricia_4_v2" },
      windows: { dir: "patricia", binary: "patricia_4_v2.exe" },
    },
  },
  {
    id: "pawny",
    name: "Pawny",
    rating: 2786,
    eloBand: { min: 2686, max: 2886 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "pawny", binary: "Pawny-1.2" },
      windows: { dir: "pawny", binary: "windows/pawny_0.3.1_x86.exe" },
    },
  },
  {
    id: "pigeon",
    name: "Pigeon",
    rating: 1836,
    eloBand: { min: 1736, max: 1936 },
    variants: ["standard"],
    platforms: { linux: { dir: "pigeon", binary: "Pigeon-1.5.1" } },
  },
  {
    id: "pulse",
    name: "Pulse",
    rating: 1615,
    eloBand: { min: 1515, max: 1715 },
    variants: ["standard"],
    platforms: { linux: { dir: "pulse", binary: "Pulse-1.6.1" } },
  },
  {
    id: "quokka",
    name: "Quokka",
    rating: 1448,
    eloBand: { min: 1348, max: 1548 },
    variants: ["standard"],
    platforms: { linux: { dir: "quokka", binary: "Quokka-2.1" } },
  },
  {
    id: "rhetoric",
    name: "Rhetoric",
    rating: 2810,
    eloBand: { min: 2710, max: 2910 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "rhetoric", binary: "Rhetoric_x32.exe" },
    },
  },
  {
    id: "roce",
    name: "Roce",
    rating: 1854,
    eloBand: { min: 1754, max: 1954 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "roce", binary: "roce39.exe" },
    },
  },
  {
    id: "rocinante",
    name: "Rocinante",
    rating: 1800,
    eloBand: { min: 1700, max: 1900 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "rocinante", binary: "Rocinante-2.0" },
      windows: { dir: "rocinante", binary: "Windows/Intel/rocinante-20-32-ja.exe" },
    },
  },
  {
    id: "rodentii",
    name: "Rodent II",
    rating: 2912,
    eloBand: { min: 2812, max: 3012 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "rodentii", binary: "RodentII-0.9.64" },
      windows: { dir: "rodentII", binary: "rodentII_x32.exe" },
    },
  },
  {
    id: "shallow-blue",
    name: "Shallow Blue",
    rating: 1712,
    eloBand: { min: 1612, max: 1812 },
    variants: ["standard"],
    platforms: { linux: { dir: "shallow-blue", binary: "Shallow-blue-2.0.0" } },
  },
  {
    id: "simplex",
    name: "Simplex",
    rating: 2396,
    eloBand: { min: 2296, max: 2496 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "simplex", binary: "Simplex-0.9.8" },
      windows: { dir: "simplex", binary: "Windows/simplex-098-32-ja.exe" },
    },
  },
  {
    id: "spacedog",
    name: "SpaceDog",
    rating: 2231,
    eloBand: { min: 2131, max: 2331 },
    variants: ["standard"],
    platforms: { linux: { dir: "spacedog", binary: "SpaceDog-0.97.7" } },
  },
  {
    id: "stash",
    name: "Stash",
    rating: 3065,
    eloBand: { min: 2965, max: 3165 },
    variants: ["standard", "chess960"],
    platforms: { linux: { dir: "stash", binary: "Stash-29.0" } },
  },
  {
    id: "stockfish",
    name: "Stockfish",
    rating: 3700,
    eloBand: { min: 1320, max: 3800 },
    uciElo: { option: "UCI_Elo", min: 1320, max: 3190 },
    skill: { option: "Skill Level", min: 0, max: 20 },
    variants: ["standard", "chess960"],
    platforms: {
      linux: { dir: "stockfish", binary: "stockfish-linux-x86-64-universal" },
      windows: { dir: "stockfish", binary: "stockfish-windows-x86-64-universal.exe" },
      darwin: { dir: "stockfish", binary: "stockfish" },
    },
  },
  {
    id: "reckless",
    name: "Reckless",
    rating: 3500,
    eloBand: { min: 3400, max: 3600 },
    variants: ["standard", "chess960"],
    platforms: {
      linux: { dir: "reckless", binary: "reckless" },
      windows: { dir: "reckless", binary: "reckless.exe" },
      darwin: { dir: "reckless", binary: "reckless" },
    },
  },
  {
    id: "supernova",
    name: "Supernova",
    rating: 2646,
    eloBand: { min: 2546, max: 2746 },
    variants: ["standard"],
    platforms: { linux: { dir: "supernova", binary: "Supernova-2.3" } },
  },
  {
    id: "tarrasch",
    name: "Tarrasch",
    rating: 1481,
    eloBand: { min: 1381, max: 1581 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "tarrasch", binary: "TarraschToyEngineV0.906.exe" },
    },
  },
  {
    id: "teki",
    name: "Teki",
    rating: 2439,
    eloBand: { min: 2339, max: 2539 },
    variants: ["standard", "chess960"],
    platforms: { linux: { dir: "teki", binary: "Teki-2" } },
  },
  {
    id: "texel",
    name: "Texel",
    rating: 3100,
    eloBand: { min: 0, max: 3200 },
    uciElo: { option: "UCI_Elo", min: -625, max: 2540 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "texel", binary: "texel64" },
      windows: { dir: "texel", binary: "texel64old.exe" },
    },
  },
  {
    id: "toga",
    name: "DeepToga",
    rating: 2843,
    eloBand: { min: 2743, max: 2943 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "toga", binary: "DeepToga1.9.6nps" },
      windows: { dir: "toga", binary: "DeepToga1.9.6nps.exe" },
    },
  },
  {
    id: "tucano",
    name: "Tucano",
    rating: 2940,
    eloBand: { min: 2840, max: 3040 },
    variants: ["standard"],
    platforms: { linux: { dir: "tucano", binary: "Tucano-9.00" } },
  },
  {
    id: "ufim",
    name: "Ufim",
    rating: 2532,
    eloBand: { min: 2432, max: 2632 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "ufim", binary: "ufim802.exe" },
    },
  },
  {
    id: "umko",
    name: "Umko",
    rating: 2488,
    eloBand: { min: 2388, max: 2588 },
    variants: ["standard"],
    platforms: { windows: { dir: "umko", binary: "w32/umko_x32.exe" } },
  },
  {
    id: "velvet",
    name: "Velvet",
    rating: 2764,
    eloBand: { min: 2664, max: 2864 },
    variants: ["standard"],
    platforms: { linux: { dir: "velvet", binary: "Velvet-1.2.0" } },
  },
  {
    id: "weiss",
    name: "Weiss",
    rating: 2982,
    eloBand: { min: 2882, max: 3082 },
    variants: ["standard"],
    platforms: { linux: { dir: "weiss", binary: "Weiss-1.2" } },
  },
  {
    id: "wildcat",
    name: "WildCat",
    rating: 2627,
    eloBand: { min: 2527, max: 2727 },
    variants: ["standard"],
    platforms: {
      windows: { dir: "wildcat", binary: "WildCat_8.exe" },
    },
  },
  {
    id: "wowl",
    name: "Wowl",
    rating: 1925,
    eloBand: { min: 1825, max: 2025 },
    variants: ["standard"],
    platforms: { linux: { dir: "wowl", binary: "Wowl-1.3.7" } },
  },
  {
    id: "wyldchess",
    name: "WyldChess",
    rating: 2682,
    eloBand: { min: 2582, max: 2782 },
    variants: ["standard"],
    platforms: { linux: { dir: "wyldchess", binary: "WyldChess-1.51" } },
  },
  {
    id: "zappa",
    name: "Zappa",
    rating: 2581,
    eloBand: { min: 2481, max: 2681 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "zappa", binary: "Zappa-1.1" },
      windows: { dir: "zappa", binary: "zappa.exe" },
    },
  },
  {
    id: "zurichess",
    name: "Zurichess",
    rating: 2830,
    eloBand: { min: 2730, max: 2930 },
    variants: ["standard"],
    platforms: { linux: { dir: "zurichess", binary: "Zurichess-1.7.4" } },
  },
  {
    id: "alouette",
    name: "Alouette",
    rating: 800,
    eloBand: { min: 700, max: 900 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "alouette", binary: "alouette64" },
    },
  },
  {
    id: "arasan",
    name: "Arasan",
    rating: 3259,
    eloBand: { min: 3159, max: 3359 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "arasan", binary: "Arasan-22.2" },
    },
  },
  {
    id: "ceechess",
    name: "CeeChess",
    rating: 2268,
    eloBand: { min: 2168, max: 2368 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "ceechess", binary: "CeeChess-1.3.2" },
    },
  },
  {
    id: "chessika",
    name: "Chessika",
    rating: 1441,
    eloBand: { min: 1341, max: 1541 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "chessika", binary: "Chessika-2.21" },
    },
  },
  {
    id: "fractal",
    name: "FracTal",
    rating: 2010,
    eloBand: { min: 1910, max: 2110 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "fractal", binary: "FracTal-1.0" },
    },
  },
  {
    id: "godel",
    name: "Godel",
    rating: 2979,
    eloBand: { min: 2879, max: 3079 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "godel", binary: "Godel-7.0" },
    },
  },
  {
    id: "jabba",
    name: "Jabba",
    rating: 2078,
    eloBand: { min: 1978, max: 2178 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "jabba", binary: "Jabba-1.0" },
    },
  },
  {
    id: "octochess",
    name: "Octochess",
    rating: 2771,
    eloBand: { min: 2671, max: 2871 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "octochess", binary: "Octochess-r5190" },
    },
  },
  {
    id: "sissa",
    name: "Sissa",
    rating: 1957,
    eloBand: { min: 1857, max: 2057 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "sissa", binary: "Sissa-2.0" },
    },
  },
  {
    id: "tunguska",
    name: "Tunguska",
    rating: 2439,
    eloBand: { min: 2339, max: 2539 },
    variants: ["standard"],
    platforms: {
      linux: { dir: "tunguska", binary: "Tunguska-1.1" },
    },
  },
  {
    id: "fairy-stockfish",
    name: "Fairy-Stockfish",
    rating: 3300,
    eloBand: { min: 3200, max: 3400 },
    uciElo: { option: "UCI_Elo", min: 500, max: 2850 },
    variants: ["standard", "chess960", "antichess", "atomic", "crazyhouse", "horde", "kingOfTheHill", "racingKings", "threeCheck"],
    platforms: {
      linux: { dir: "fairy-stockfish", binary: "fairy-stockfish" },
      windows: { dir: "fairy-stockfish", binary: "fairy-stockfish.exe" },
      darwin: { dir: "fairy-stockfish", binary: "fairy-stockfish" },
    },
  },
];

/** Engines shipped for `os`. This is the only place that branches on the OS. */
export function platformEngines(os: EngineOS): EngineCatalogEntry[] {
  return ENGINE_CATALOG.filter((entry) => entry.platforms[os] !== undefined);
}

export function catalogEntry(id: string): EngineCatalogEntry | undefined {
  return ENGINE_CATALOG.find((entry) => entry.id === id);
}

/** The shipped binary for an entry on `os`, if any. */
export function engineBinary(entry: EngineCatalogEntry, os: EngineOS): EngineBinary | undefined {
  return platformEngines(os).find((item) => item.id === entry.id)?.platforms[os];
}

export function supportsVariant(entry: EngineCatalogEntry, variant: VariantKey): boolean {
  return entry.variants.includes(variant);
}

/** Engines that support `variant`, optionally limited to one platform. */
export function enginesForVariant(variant: VariantKey, os?: EngineOS): EngineCatalogEntry[] {
  const pool = os ? platformEngines(os) : ENGINE_CATALOG;
  return pool.filter((entry) => supportsVariant(entry, variant));
}

type EngineLike = { id: string; name: string; path: string };

/** The catalog entry behind an installed engine, from its bundled id, path or name. */
export function catalogEntryForEngine(engine: EngineLike): EngineCatalogEntry | undefined {
  if (engine.id.startsWith("bundled-")) {
    const entry = catalogEntry(engine.id.slice("bundled-".length));
    if (entry) return entry;
  }
  const segments = engine.path.replaceAll("\\", "/").split("/");
  const byPath = ENGINE_CATALOG.find((entry) =>
    Object.values(entry.platforms).some(
      (item) => item !== undefined && segments.includes(item.dir),
    ),
  );
  if (byPath) return byPath;
  const name = engine.name.toLowerCase();
  return ENGINE_CATALOG.filter((entry) => name.startsWith(entry.name.toLowerCase())).sort(
    (a, b) => b.name.length - a.name.length,
  )[0];
}

/** Target strength range for the graded opponent ladder. */
export const LADDER_RANGE = { min: 0, max: 3600 } as const;

/** Catalog engines sorted by representative strength. */
export function ladderEngines(os?: EngineOS): EngineCatalogEntry[] {
  const pool = os ? platformEngines(os) : ENGINE_CATALOG;
  return [...pool].sort((a, b) => a.rating - b.rating);
}

/** The engine closest to `target` strength, for matchmaking at any ladder rung. */
export function ladderEngineFor(target: number, os?: EngineOS): EngineCatalogEntry | null {
  const pool = ladderEngines(os);
  if (pool.length === 0) return null;
  const clamped = Math.min(Math.max(target, LADDER_RANGE.min), LADDER_RANGE.max);
  return pool.reduce((best, engine) =>
    Math.abs(engine.rating - clamped) < Math.abs(best.rating - clamped) ? engine : best,
  );
}

export type LadderRung = { target: number; engine: EngineCatalogEntry };

/** Evenly spaced rungs across the ladder, each backed by the closest engine. */
export function ladderRungs(step = 100, os?: EngineOS): LadderRung[] {
  const rungs: LadderRung[] = [];
  for (let target = LADDER_RANGE.min; target <= LADDER_RANGE.max; target += step) {
    const engine = ladderEngineFor(target, os);
    if (engine) rungs.push({ target, engine });
  }
  return rungs;
}

/** Local engines the user actually has, whether staged with the app or installed by hand. */
export function installedEngines(engines: Engine[]): LocalEngine[] {
  return engines.filter(
    (engine): engine is LocalEngine => engine.type === "local" && Boolean(engine.path),
  );
}

/** Whether any local engine is available to run. */
export function hasUsableEngine(engines: Engine[]): boolean {
  return installedEngines(engines).length > 0;
}

/** Whether an available engine can play `variant`. */
export function hasEngineForVariant(engines: Engine[], variant: VariantKey): boolean {
  return installedEngines(engines).some((engine) => {
    const entry = catalogEntryForEngine(engine);
    if (entry) return supportsVariant(entry, variant);
    if (variant === "standard") return true;
    return (engine.settings ?? []).some((setting) => setting.name === "UCI_Variant");
  });
}

/** Installed engines that expose UCI Elo or a skill option, for the graded ladder. */
export function strengthLimitedEngines(engines: Engine[]): LocalEngine[] {
  return installedEngines(engines).filter((engine) => {
    const entry = catalogEntryForEngine(engine);
    return Boolean(entry?.uciElo || entry?.skill);
  });
}
