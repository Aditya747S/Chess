# Adaptive widget library (`ui::widgets`)

Reusable GPUI widget foundation matching the current Aero/Mantine design
(when the native baseline is 100%, it equals the old CSS at root 125%).
Pure layout/state/policy logic lives in the default feature; GPUI rendering is
behind the existing `gpui-ui` feature. No user-facing strings are stored in the
widgets: callers pass localized `SharedString` labels, tooltips, titles, error
text and button captions.

## Feature gating

- Default (`default = []`): `policy`, `state`, `duration`, `table`,
  `virtual_list` compile with no GPUI dependency and are unit-tested by
  inspection.
- `gpui-ui`: adds `widgets::gpui`, a set of `RenderOnce` builders/functions
  composed from GPUI primitives and `gpui-component`'s `Input`/`Textarea`/
  `Select`/`Slider` states plus `Tooltip`. `ui::gpui_widgets` re-exports it.
- `lib.rs` re-exports the common pure types at the crate root.

## Pure API

- `policy`: `ControlSize::{Default,Medium,Compact,Mini}` (Mantine sm/xs/
  compact-sm/compact-xs rem tiers), `ButtonVariant::{Default,Filled,Light,
  Outline,Subtle,Danger}`, `ControlSizing`, `button_sizing`, `input_sizing`,
  `textarea_height`, `menu_item_sizing`, `tab_sizing`, `GapToken`,
  `ellipsize_text`, `fit_label`, `FittedLabel`, `progress_fraction`, `Tone`,
  derived geometry helpers (`checkbox_size`, `switch_geometry`,
  `menu_min_width`, `dialog_max_width`).
- `state`: `ControlState` (`disabled`/`read_only`/`loading`/`invalid`/`focused`,
  `interactive`, `editable`, `focusable`, `show_focus_ring`,
  `aria_disabled`), `dialog_key_action` (Escape/Enter modal rules),
  `move_selection` / `navigate_selection`, `AccordionState`, bounded
  `ToastQueue<T>` (default cap `MAX_TOASTS = 4`, drops oldest), `TextRules`,
  `ValidationIssue`, `validate_text`, `enforce_max_chars` (Unicode scalar
  safe), `parse_number`, `clamp_number`, `step_number`, `parse_hex_color`,
  `filter_labels_into` (bounded autocomplete matches), slider fraction/value/
  `snap_to_step` helpers.
- `duration`: `DurationUnit::{Milliseconds,Seconds,Minutes,Hours}`,
  `parse_duration_ms` (exact fractional millisecond parsing, no lossy floats),
  `DurationUnit::to_ms/from_ms`, `time_seconds`, `format_duration`.
- `table`: `SortState`, `SortDirection`, `TableColumnSpec` (text/numeric),
  `column_policy`, `resolve_columns` wrapping `metrics::resolve_table_layout`.
  Numeric columns stay fixed/no-wrap; text columns flex with min-width 0.
- `virtual_list`: `VirtualListWindow`, `virtual_list_window` (clamped,
  overscan capped at `MAX_OVERSCAN = 32`, safe for invalid geometry/negative
  scroll), `visible_slice`, `virtual_content_height`, `virtual_row_offset`.

## GPUI API (`gpui-ui`)

All builders take `&ThemeTokens` and `&LayoutMetrics` (or `FontScale` in
existing callers converted via `gpui_ui::layout_metrics`) and use `SharedString`
labels supplied by the caller.

### Primitives (`gpui::primitives`)

- `button` / `icon_button` (`Button`): six variants, four size tiers, icon-only
  square sizing, `disabled`, `loading` spinner + no activation, `selected`
  ARIA, tooltip (explicit or label), ellipsized label, keyboard Enter/Space,
  focus ring, full-width/grow options.
- `text_field` (`TextField`): wraps `Entity<InputState>`, adaptive height,
  label/error/hint, optional max-char counter (`value_len/max`), monospace,
  disabled/read-only/invalid/focus ring. Enforce live limits in an
  `InputEvent::Change` subscription with `clamp_input_chars` (or
  `clamp_textarea_chars` for `TextAreaField`).
- `textarea_field` (`TextAreaField`): wraps `Entity<TextareaState>` with
  `rows`/`max_rows` converted to metric heights; same validation/counter states.
- `new_select_state`, `new_searchable_select_state`,
  `new_autocomplete_state`, `set_select_items`, `filtered_option_indices`,
  `SelectField` (`SelectField`): wraps `Entity<SelectState<SearchableVec<...>>>`.
- `number_input` (`NumberInput` + `NumberInputSpec`): numeric `InputState`
  plus +/- buttons clamped to min/max/step; disabled at bounds; optional
  `on_step` callback and localized tooltips; `monospace`, `decimals`.
- `slider_field` (`SliderField`): wraps `Entity<SliderState>` with localized
  `accessibility_label`, label and accent color.
- `checkbox` / `switch` / `radio_group` / `segmented_control` /
  `toggle_button_group` (`Choice`, `ToggleChoice`): keyboard Space/Enter,
  focus rings, disabled options, tooltips, adaptive mark/switch geometry.
- `color_swatch` / `color_input`: hex parsing with live swatch preview, invalid
  border state, swatch selection/focus.
- `duration_input`: text field + unit select; `value_ms(&App)` parses using
  `duration::parse_duration_ms`.
- `badge`, `status_badge`, `chip` (removable close button with localized
  tooltip), `progress_bar` (clamped 0..=1). Tones map to theme tokens
  (`Neutral/Accent/Info/Success/Warning/Danger`).

### Layout/navigation/data/overlays

- `v_stack`, `h_stack`, `h_group`, `v_group` (gap tokens), `divider`,
  `paper`, `panel`, `card`, `scroll_area`, `h_scroll_area`, `empty_state`.
- `tab_strip` (`TabStrip`, `TabItem`): underline default and optional pill
  style; Tab role/ARIA, Left/Right/Home/End selection, Enter/Space, tooltips.
- `menu_panel` / `popup_menu_surface` / `popover_panel`, `menu_item`
  (`MenuItem`, growable label + optional icon/shortcut/tooltip/disabled),
  `menu_label`, `menu_separator`.
- `breadcrumb` (`Breadcrumb`, `BreadcrumbItem`): wrapping trail, clickable
  segments with keyboard activation, tooltips.
- `collapsible` (`Collapsible`): disclosure panel with chevron, keyboard/click
  toggle; compose with `AccordionState` for single/multi-open accordions.
- `table_shell`, `table_header` (`TableHeader`, `TableColumn::text/numeric`,
  sortable headers with arrow, click/Enter/Space, ARIA toggled), `table_row`
  (hover/selected background, caller chains click/double-click), `table_cell`,
  `table_text_cell` (numeric fixed nowrap; text wraps/truncates by policy).
  Share columns as `Rc<[TableColumn]>` to avoid per-frame Vec allocation.
- `virtual_list`: wraps GPUI `uniform_list`, rendering only GPUI's requested
  visible range via `render_range`; use `VirtualListWindow` math for custom
  scrollers and tests.
- `dialog` (`Dialog`): overlay/occluding modal, header with localized close
  tooltip, fixed footer, bounded max width (`22rem` scaled), scrollable body
  (`min_h_0` + `overflow_y_scroll`), Escape close, optional Enter confirm
  (`confirm_on_enter`, disable for multiline forms). Focus is taken on first
  open like Fast's modal.
- `confirm_dialog`: localized title/description/cancel/confirm labels,
  destructive danger variant.
- `toast_card` / `toast_overlay` (`ToastMessage`) and bounded `ToastQueue`:
  bottom-right host, tone dot/border, optional localized dismiss button.
- `attach_tooltip` helper over `gpui_component::tooltip::Tooltip`.

## Adaptive and token rules

- All heights/paddings/gaps/radii/font sizes come from `LayoutMetrics`
  (`ui::metrics`) and `TextRole` (`ui::typography`); no raw pixel sizes or
  font literals are used for controls. Structural 1px borders and ratio-derived
  helpers (e.g. switch thumb 0.75 of track height, spinner 0.72 icon) are
  relative.
- `ControlSize` heights/paddings derive from `ControlMetrics` rem tiers
  (`Default=2.25rem`, `Medium=1.875rem`, `Compact=1.625rem`,
  `Mini=1.375rem` at the 100% baseline), scaling uniformly with `FontScale`.
  Input height additionally scales the floor by the role line-height ratio so
  larger roles/locales grow controls.
- Labels: `LabelPolicy`/`fit_label`/`ellipsize_text` preserve font size; long
  labels truncate at char boundaries with `…` and request a tooltip; wrapping
  policies grow height. Buttons/tabs/menu/breadcrumb/collapsible/table headers
  and checkbox/radio/segmented labels attach tooltips; fields attach their
  label tooltip when given an element `id`.
- Table columns resolve via the pure table math; numeric columns keep fixed
  widths and never wrap; flexible text columns wrap/ellipsize and stay
  usable without overlapping.
- Virtual lists only render the window returned by `virtual_list_window`
  (bounded visible rows + capped overscan), never the full collection.
- Colors come from `ThemeTokens` (Aero semantic + Mantine equivalents, plus
  added overlay/on_accent/tooltip tokens ported from `aero.css`). Tones use
  status tokens with alpha derivation rather than raw colors.
- Labels/errors/tooltips/counters are caller-localized; only non-word symbols
  (`×`, `−`, `+`, `✓`, `▲/▼`, `↕`, `›`, `▸/▾`, `…`) are embedded.

## Tests written (by inspection – not compiled/run)

- `policy.rs`: button tier ordering and scale linearity; input/textarea role
  and scale growth; label ellipsis/wrap/tooltip behavior incl. pseudo-long
  factors; gap token scaling and progress clamping.
- `state.rs`: disabled/read-only/loading/focus helper matrix; Escape/Enter
  dialog actions; bounded/wrapping selection movement; accordion single vs
  multiple; bounded toast queue; text validation/bounded Unicode char limits;
  number/step/clamp/color/slider/autocomplete helpers.
- `duration.rs`: exact ms round-trip through seconds; unit/fraction parsing and
  invalid inputs; unit conversion/formatting.
- `table.rs`: sort toggle; fixed numeric vs flexible text column resolution and
  overflow; min-width floors; translation expansion.
- `virtual_list.rs`: bounded window/overscan cap/bounds/end clamp, invalid
  geometry/NaN/negative scroll, visible slice slicing, huge list window size,
  content height/row offsets.

## Current gaps / unverified risks

- Nothing here was compiled or run (`gpui-ui` requires network/fetch); GPUI
  calls mirror Fast/native shell patterns but API mismatches are possible.
- `gpui_component::input::InputState`/`SelectState`/`SliderState` are owned by
  `gpui-component`; live read-only/disabled enforcement on those stateful
  controls is visual only in this layer (callers should ignore events or not
  render editing affordances), and live max-length clamping needs a caller
  `InputEvent` subscription using `enforce_max_chars`.
- `Input`/`Textarea`/`Select` render through `gpui-component` theming
  (`gpui_ui::apply_component_theme`); exact focus ring/disabled internals may
  still need tuning once compiled.
- Popover/modal shadows use the existing border tokens; GPUI shadow painting
  from `ThemeTokens::shadow_*` is not wired yet. Tooltip colors are exposed as
  tokens but `Tooltip` styling remains `gpui-component`-owned.
- Icons are caller-supplied glyph `SharedString`s; bundled SVG/file icon
  assets and sizing for SVG paths are app wiring (no assets embedded here).
- Right-to-left mirroring (Arabic) inherits GPUI layout direction when the app
  sets it; widget paddings currently use symmetric metrics.
- Animation transitions (switch thumb slide, busy/indeterminate progress,
  toast timers) are left to the screen/app layer; loading state is a static
  spinner ring. Accordion uses controlled `Collapsible` + `AccordionState`;
  there is no internal focus-trap restore stack beyond initial dialog focus.
