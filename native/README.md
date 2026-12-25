# Chess native (GPUI) workspace (v0.4.0)

All-Rust desktop build of Chess using the GPUI stack from
[Disservin/fast](https://github.com/Disservin/fast). The existing Tauri app at
the repository root, commit `6ec75e5` tagged `v0.3.3`, remains the behavioural
and visual reference until the native build reaches parity and replaces it.
That exact commit is the baseline — including its engine kill-on-request fix
(never rely on an engine honouring `quit` while busy), variant handling,
kibitzer selection and multi-window features.

Current implementation status and gaps are tracked in [`STATUS.md`](STATUS.md).
Code in this workspace has not been compiled or test-run in this pass; treat it
as inspection-written until verified.

## Non-negotiable invariants

Read `ARCHITECTURE.md` before adding code. In short:

- **Single engine owner.** Only `engine::EngineSupervisor` spawns or signals
  engine processes. Events carry `(engine_id, generation)`; stale events are
  dropped. Every exit path has a reason. Logs and channels are bounded.
- **Typography and adaptive layout.** The native baseline at 100% equals the
  old app rendered at 125% font size (old spacing at 100% was too large); this
  is persisted under `font-size-v3` with old v2/legacy values migrated by
  `round(old / 1.25)` and retained for rollback. All font sizes come from
  `ui::typography`; no raw sizes in screens. Sizes 70–150% scale uniformly.
  Native layout must do better than the old CSS when text grows or
  translations are longer: control heights, gaps, row heights and padding
  derive from the typography/layout metrics (not hardcoded pixels), and labels
  wrap, grow or ellipsize with tooltips instead of clipping or overlapping.
  DPI and font scale are independent.
- **Languages.** All 19 locales and the 2,669 existing keys stay. No hardcoded
  user-facing strings. Missing/extra keys and placeholders are CI-checked.
- **Design.** Current CSS tokens/assets are the source of truth. Do not import
  Fast's theme, fonts, spacing or screen layouts.
- **Data.** Existing user data opens unchanged or via a tested lossless
  migration. Atomic writes, backups, rollback. Never modify source imports.
- **Threading.** UI state is main-thread only. Long work runs off the UI thread
  and is cancellable. No unbounded channels, logs, caches or result sets.
- **No parity gaps.** The complete v0.3.3 source and tests are available. Every
  existing behaviour in a domain must be ported, not listed as a future gap.
  Only leave something out if the full source shows it is truly external or
  platform-blocked, and cite the exact source file/reason in the report.
- **Speed + low RAM.** Prefer streaming over collecting, `Arc`/`SharedString`
  over cloning big values, bounded buffers with fixed capacity, preallocated
  capacity when a bound is known, and no per-frame allocations in rendering.
  Release profile uses thin LTO, one codegen unit and stripped symbols.

## License

GPL-3.0. Parts derived from Disservin/fast (GPL-3.0-or-later) retain their
notices; see `THIRD_PARTY_NOTICES.md`.
