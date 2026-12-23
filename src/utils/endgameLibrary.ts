/**
 * The shipped endgame catalogs (Lucas `endings*.ini`), grouped for browsing.
 *
 * Files are kept in their original format; this only parses, groups and
 * validates them in memory. A catalog that fails to load is skipped rather
 * than failing the whole library.
 */

import { positionFromFen } from "./chessops";
import { parseEndingsIni, type IniEndingEntry } from "./trainingFormats";

export type EndgameSourceId = "endings0" | "endings1" | "endingsM";

export type EndgameSection = {
  name: string;
  entries: IniEndingEntry[];
};

export type EndgameSource = {
  id: EndgameSourceId;
  label: string;
  sections: EndgameSection[];
};

/** Rows rendered at once; a catalog file can hold thousands of positions. */
export const ENDGAME_SOURCE_FILES: { id: EndgameSourceId; label: string; url: string }[] = [
  { id: "endings0", label: "Endgame Catalog 1", url: "/training/endings0.ini" },
  { id: "endings1", label: "Endgame Catalog 2", url: "/training/endings1.ini" },
  { id: "endingsM", label: "Mate Endings", url: "/training/endingsM.ini" },
];

/** A FEN is kept only when chessops can set the position up as a real game. */
export function isPlayableFen(fen: string): boolean {
  return positionFromFen(fen)[0] !== null;
}

/** Groups entries by their INI section, dropping unplayable positions. */
export function groupEndgameSections(entries: IniEndingEntry[]): EndgameSection[] {
  const sections: EndgameSection[] = [];
  const byName = new Map<string, EndgameSection>();
  for (const entry of entries) {
    if (!isPlayableFen(entry.fen)) continue;
    let section = byName.get(entry.section);
    if (!section) {
      section = { name: entry.section, entries: [] };
      byName.set(entry.section, section);
      sections.push(section);
    }
    section.entries.push(entry);
  }
  return sections;
}

/** Builds the library from already-read file contents; missing files are skipped. */
export function endgameLibraryFromTexts(
  texts: Partial<Record<EndgameSourceId, string>>,
): EndgameSource[] {
  const sources: EndgameSource[] = [];
  for (const file of ENDGAME_SOURCE_FILES) {
    const text = texts[file.id];
    if (text == null) continue;
    const sections = groupEndgameSections(parseEndingsIni(text));
    if (sections.length > 0) {
      sources.push({ id: file.id, label: file.label, sections });
    }
  }
  return sources;
}

/** Case-insensitive match on label, FEN or section name. */
export function searchEndgameEntries(
  sections: EndgameSection[],
  query: string,
): IniEndingEntry[] {
  const entries = sections.flatMap((section) => section.entries);
  const needle = query.trim().toLowerCase();
  if (!needle) return entries;
  return entries.filter(
    (entry) =>
      entry.label.toLowerCase().includes(needle) ||
      entry.fen.toLowerCase().includes(needle) ||
      entry.section.toLowerCase().includes(needle),
  );
}

async function fetchEndgameText(url: string): Promise<string | null> {
  try {
    const response = await fetch(url);
    if (!response.ok) return null;
    return await response.text();
  } catch {
    return null;
  }
}

let libraryCache: Promise<EndgameSource[]> | null = null;

/** Loads the three catalogs once per session and caches the result. */
export function loadEndgameLibrary(): Promise<EndgameSource[]> {
  if (!libraryCache) {
    libraryCache = Promise.all(
      ENDGAME_SOURCE_FILES.map(async (file) => ({
        id: file.id,
        text: await fetchEndgameText(file.url),
      })),
    ).then((files) => {
      const texts: Partial<Record<EndgameSourceId, string>> = {};
      for (const file of files) {
        if (file.text != null) texts[file.id] = file.text;
      }
      return endgameLibraryFromTexts(texts);
    });
  }
  return libraryCache;
}
