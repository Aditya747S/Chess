# Design and localization baseline (captured from current app)

These facts are the acceptance baseline for the native rewrite. Do not change
the design; port it.

## Colour and tokens
- Primary token source: `src/styles/theme.ts` (`workbenchTokens`) plus semantic
  `--ui-*` / Mantine tokens in `src/styles/aero.css`, `global.css` and component
  CSS modules.
- Default Aero palette (from `theme.ts`): chrome `#e6f0fc` / `#c9dff6`, chrome
  border `#6f92b7`, dock header `#dceafb`/`#bad4f0`/`#a3c2e6`, active dock
  header `#f2bb42`, board canvas `#617696`/`#475a78`/`#32435e`, board frame
  `#2f3845`, panel `#f5f8fc`, scoresheet `#ffffff`, active move `#12171e` /
  `#ffffff`, clock `#07090d` / `#f4f7fb`, ink `#142c48`, soft ink `#4e6b89`,
  accent `#1f7fd4`, warn `#d98218`, danger `#c93636`, success `#2e8b43`.
- Font stack: `"Noto Sans", "Liberation Sans", "DejaVu Sans", sans-serif`.
  Headings weight 600. Default radius `sm`.
- User theme presets: add/remove/rename presets with accent, optional surface
  and scheme (`light`/`dark`/`auto`) in `src/components/settings/themePresets.ts`.
- Board themes/textures and custom piece sets are separate from app chrome and
  must be preserved.

## Text size
- Persisted setting: new native key `font-size-v3`, default 100, range
  70–150. The new 100% baseline equals the old app at root font-size 125%
  (rem-derived values ×1.25; fixed-px CSS values unchanged). The commit rule
  keeps v0.3.3's `snapToFive(value, threshold = 1)` (72 and 73 stay unchanged;
  71 → 70, 74 → 75).
- Migration: old `font-size-v2` (or legacy `font-size`) value O maps to
  `clamp(70, 150, round(O / 1.25))` (old 125 → new 100, old 100 → 80, old
  150 → 120); old keys stay untouched for rollback. Old slider preview only
  changes the label; commit applies on release.
- Current CSS mixes `rem` (scales with root) and fixed `px` values. The new
  native metrics must still adapt when text/locale grow, but the baseline
  spacing/typography at default 100% is the old 125% look (old 100% gaps were
  considered too large).
- Engine-log row estimate scales with the setting (`30 * fontSize / 100`).

## Languages
- 19 locale files in `src/translation/`: `en-US`, `en-GB`, `pt-PT`, `zh-CN`,
  `ru-RU`, `uk-UA`, `be-BY`, `nb-NO`, `pl-PL`, `es-ES`, `it-IT`, `fr-FR`,
  `tr-TR`, `ko-KR`, `zh-TW`, `de-DE`, `cs-CZ`, `ar-EG`, `hi-IN`.
- `en-US` has 2,669 flat keys. All locales currently have zero missing keys
  relative to `en-US`; some have extra keys (e.g. `ar-EG` 2,943, `ru-RU` 2,810).
- `i18next.config.ts` uses `keySeparator: false`: dots are part of key names.
  Preserve exact keys and placeholders; preserve configured preserve patterns.
- Locale codes and JSON files stay unchanged; no re-keying during the rewrite.

## App identity and data locations (verify with platform/data workstream)
- Tauri app identity and bundle settings live in `src-tauri/tauri.conf.json`.
- Current document directory default is `<Documents>/Chess`; databases, engines
  and puzzles directories are configurable (see `src/utils/directories.ts`,
  `src/state/atoms.ts`).
- Many UI settings are stored in WebView localStorage via `atomWithStorage`
  (for example `font-size-v2`); migration must preserve these.
