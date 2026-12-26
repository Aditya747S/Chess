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
- `color`: strict `#RRGGBB` normalization, relative luminance, board coordinate
  contrast, `is_light_color`, HSV/hex conversions, swatch check colour.
- `date`: `Date`, `DateFormat` (`YYYY-MM-DD` / `YYYY.MM.DD`), leap-year month
  lengths, strict parsing/formatting, min/max bounds, clearable parse errors,
  `Month`/`parse_year` pickers, 42-cell `CalendarMonth` grid, keyboard actions.
- `animation`: Mantine/CSS durations (`BUTTON/SWITCH/SEGMENTED/PROGRESS/MODAL/
  POPOVER/MENU/TOOLTIP/CONTEXT/TIMING`), toast auto-close 4000ms/transition
  250ms/limit 5, easing/fade-down/pop/switch-thumb/busy-segment helpers,
  reduced-motion helper.
- `icon`: canonical asset path hooks for all 145 v0.3.3 Tabler icon names and
  19 custom `Fi*` ribbon icons (`icons/tabler/*.svg`, `icons/ribbon/*.svg`),
  `IconSpec::{asset,glyph,named}`.
- `overlay`: Mantine z-index levels (app 100/modal 200/popover 300/overlay 400/
  context-menu 9999), deferred priorities, overlay shadows, tooltip defaults and
  theme (`ribbon` 350ms bottom, `board_action` 250ms right, multiline), logical
  direction padding helpers, context-menu/popover viewport placement, menu
  keyboard navigation skipping disabled items, range-slider normalisation,
  slider mark fractions, NumberInput parse/clamp/snap, modal size tokens.
- `state`: `ControlState` (`disabled`/`read_only`/`loading`/`invalid`/`focused`,
  `interactive`, `editable`, `focusable`, `show_focus_ring`,
  `aria_disabled`), `edit_key_allowed`/`select_key_allowed`/`pointer_allowed`
  event-enforcement policy, `dialog_key_action` (Escape/Enter modal rules),
  `focus_cycle_next`, `move_selection` / `navigate_selection`, `AccordionState`,
  bounded `ToastQueue<T>` (`MAX_TOASTS = 5`) and timed `NotificationHost<T>`
  (limit 5, 4s auto-close, per-toast overrides, priority ordering, hover/focus
  pause/resume, `tick(dt)` expiry, display order, progress fraction), `TextRules`,
  `ValidationIssue`, `validate_text`, `enforce_max_chars` (Unicode scalar
  safe), `parse_number`, `clamp_number`, `step_number`, `parse_hex_color`,
  `filter_labels_into` (bounded autocomplete matches), slider fraction/value/
  `snap_to_step` helpers.
- `drag`: `DRAG_START_THRESHOLD_PX = 8.0` (DirectoryTree), distance check,
  reorder insertion slots and `reorder_move`, list drop-slot calculation.
- `duration`: `DurationUnit::{Milliseconds,Seconds,Minutes,Hours}`,
  `parse_duration_ms` (exact fractional millisecond parsing, no lossy floats),
  `DurationUnit::to_ms/from_ms`, `time_seconds`, `format_duration`.
- `table`: `SortState`, `SortDirection`, `TableColumnSpec` (text/numeric),
  `column_policy`, `resolve_columns` wrapping `metrics::resolve_table_layout`,
  `PaginationState` (mantine-datatable page/range/ellipsis controls). Numeric
  columns stay fixed/no-wrap; text columns flex with min-width 0.
- `virtual_list`: `VirtualListWindow`, `virtual_list_window` (clamped,
  overscan capped at `MAX_OVERSCAN = 32`, safe for invalid geometry/negative
  scroll), `virtual_list_window_variable` (prefix-offset rows for the current
  app's variable-height logs/game selector), `visible_slice`,
  `virtual_content_height`, `virtual_row_offset`.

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

### New/closed behaviours in the follow-up

- **Event enforcement**: `TextField`, `TextAreaField`, `SelectField`,
  `NumberInput`, `ColorInput`, `DurationInput`, `SliderField` attach capture
  key guards and pointer-blocking `.occlude()` overlays using
  `edit_key_allowed`/`select_key_allowed`/`pointer_allowed`; disabled blocks
  all events, read-only text allows selection/copy but blocks edits/paste/cut,
  read-only select/slider blocks value changes. Custom controls already gate
  click/key handlers by disabled state.
- **Bounded length**: `clamp_input_chars`/`clamp_textarea_chars` plus
  `subscribe_input_max_chars`/`subscribe_textarea_max_chars` wire live
  `InputEvent::Change` clamping into `InputState`/`TextareaState`.
- **Shadows/z/layers**: `aero_box_shadows` converts `ThemeTokens::shadow_*`
  into GPUI `BoxShadow` layers; dialog/toast/popover/menu/context-menu apply
  shadows; `floating_layer`/`popover_at` use `anchored`+`deferred` priorities
  from `OverlayLayer`; modal/dialog uses `OverlayLayer::Modal`, context menu
  9999/priority 9; modal sizes/tokens (`xs..xl`) and shadow/fade-down animation.
- **Tooltip internals**: `TooltipConfig` defaults/overrides, `tooltip_theme`
  (aero tooltip bg/fg/border/radius/padding + popover shadow) and
  `tooltip_bubble` themed surface. Hover positioning still uses
  `gpui-component::tooltip::Tooltip` because `.tooltip` expects its `AnyView`;
  custom overlays can render `tooltip_bubble` through `floating_layer`.
- **Icons**: `IconSpec` supports SVG asset paths via GPUI `svg().path(...)` with
  glyph fallback; `render_icon`, `asset_icon_button`, `Button::icon_asset`,
  `MenuItem::icon_spec`. Current Tabler/ribbon names map to canonical asset
  paths; app supplies the SVG assets.
- **RTL**: current v0.3.3 app never sets `dir=rtl` (MantineProvider defaults
  LTR), so widgets default LTR; `WidgetDirection`, `inline_pair`, `padding`
  and logical placement helpers implement Mantine's logical CSS behaviour when
  the host sets RTL. Context menu flips under RTL.
- **Animations/timers**: loading button pulsing spinner, animated/striped
  progress highlight, `busy_bar` indeterminate segment, switch thumb
  `with_animation` slide using 160ms cubic easing, dialog fade-down; toast
  progress + timed `NotificationHost` (pause/resume, auto-close/priority/limit).
- **Focus/keys/context menu**: dialog captures Tab/Shift+Tab with
  `focus_order`, restores `return_focus` on close/confirm, Escape/Enter,
  backdrop/close button; context menu implements placement, click-outside,
  Escape, ArrowUp/Down/Home/End skipping disabled, loop, item icons/danger/
  shortcuts and shadow; radio/segmented groups support arrow/home/end focus +
  selection.
- **Date/colour/slider/number/table/drag**: `DateInputField` strict parse/min/max/
  clearable + `calendar_panel`; `ColorInput` strict hex + swatch grid +
  `ColorSwatch` selection + HSV/luminance helpers; `progress_bar_animated`/
  `busy_bar`; `SliderField` marks/range/guards + `range_slider_field`;
  `NumberInput` parse/clamp/snap/read-only; `pagination_bar` with
  `PaginationState`; `virtual_list_window_variable` for variable rows; pure
  drag threshold/reorder/drop-slot helpers matching DirectoryTree/tab DnD.

## Tests written (by inspection – not compiled/run)

43 pure `#[test]` functions (previously 20) add coverage for drag start
threshold/reorder slots, strict hex/colour
normalisation, luminance/contrast, HSV round-trips, date parsing/leap years/
bounds/clearable/months/years/42-cell grid, animation durations/easing/fade/
switch thumb/busy segment, icon path mapping for all 19 ribbon icons/Tabler,
z levels, RTL logical padding/placement, tooltip defaults/theme/shadows, menu
navigation skipping disabled, range slider clamping/min-range, NumberInput
parse/empty/min/step, key/pointer enforcement for read-only/disabled/loading,
focus cycling, timed notification host pause/resume/expiry/priority/limit,
pagination ranges/ellipsis, and variable-height virtual windows.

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

## Genuine remaining blockers / unverified compile risks

- Nothing here was compiled or run (`gpui-ui` requires network/fetch and the
  task forbids compiling); GPUI calls mirror Fast/native shell patterns but API
  mismatches remain possible until a build pass is allowed.
- `gpui-component`'s `Tooltip::new(...).build(window, cx)` is still the hover
  positioning mechanism because GPUI's `.tooltip` closure expects its view
  type; tooltip tokens/config are provided via `tooltip_theme`/`tooltip_bubble`
  for custom overlays. The component's internal tooltip chrome cannot be
  restyled through the existing `gpui_ui::apply_component_theme` bridge without
  editing `gpui_ui.rs` (outside the permitted scope).
- GPUI's `uniform_list` only virtualizes fixed-height rows; `virtual_list`
  wraps it for fixed rows and `virtual_list_window_variable` provides the
  bounded math for variable-height logs/selectors, whose GPUI scroller is not
  built because no variable-height GPUI list primitive is available in the
  pinned API.
- `gpui_component` `InputState`/`SelectState`/`SliderState` remain the editing
  engines; disabled/read-only enforcement is done by capture key guards +
  occluding overlays around the component, so IME/caret/selection visuals are
  still component-owned. Live max-length is wired through the subscription
  helper; callers must keep the returned `Subscription` alive.
- OS reduced-motion detection, pointer/touch event mapping for hover tooltips
  and custom embedded SVG bytes are app-level wiring; pure helpers use the
  supplied `reduce_motion` flag and asset paths.
- Icon binaries are not embedded; app must ship the 145 Tabler SVG assets and
  19 custom ribbon SVGs (or provide glyph fallbacks) at the canonical paths.
- Animated width transitions/hover color fades rely on GPUI animation hooks or
  static states where the pinned GPUI lacks CSS transitions; state changes are
  functional and keyed mount animations are supplied for spinner/progress/
  switch/dialog/toast progress.
- Date picker month navigation and month/year picker GPUI panels are pure
  models plus day-grid panel; there is no separate Mantine MonthPicker/
  YearPicker popup component beyond `Month`/`parse_year` pure parsing.
