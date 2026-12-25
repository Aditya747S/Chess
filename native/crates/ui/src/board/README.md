# Board foundation

Pure board logic lives in `geometry`, `model`, `shapes`, `style`, `texture`,
`animation`, `editing` and `material`; GPUI rendering/input lives behind
`#[cfg(feature = "gpui-ui")]` in `gpui_board`. Rules come from
`chess_core::GamePosition` / `chess_core::Move`; nothing duplicates legal move,
outcome, pocket, check-counter or castling rules.

## Pure API

### Position, interaction and variant helpers (`model.rs`)
- `BoardModel::new(GamePosition)` caches the legal move list, piece grid and
  per-origin destination bitmasks (`[u64; 64]`), rebuilt only on position
  changes. `piece_at()` / `pieces()` / `legal_moves()` / `check_square()` /
  `is_checkmate()` / `outcome()` / `goal_squares()` / `remaining_checks()` /
  `pockets()` / `pocket_count()` / `promoted()`.
- `pointer_down_at(&BoardGeometry, point, button, modifiers)` converts a point
  to a square and supports click/drag/drop; `pointer_down`, `pointer_move`,
  `mark_dragging`, `pointer_up` are the square-level primitives. `apply_move`
  plays a legal move locally; otherwise the owner applies returned `Move`s and
  calls `set_position_with_last_move`.
- `BoardOptions` mirrors v0.3.3 defaults: `auto_promote = true`,
  `erase_annotations_on_click = false`, `coordinates = Off` (`show-coordinates-v2`
  default "no"), `scroll_through_moves = true` (`board-scroll`), plus `editing`,
  `force_en_passant`, `click_arrows`, `allow_moves` and `AnimationSettings`.
  `InputMode::{ClickOnly, DragOnly, Both}` maps the `move-method` drag/select/
  both setting; `Movable` maps `both/white/black/turn/none`.
- Promotion: `promotion()`, oriented `promotion_roles()` (four roles plus King
  in Antichess), `choose_promotion`, `cancel_promotion`; auto-queen except
  Antichess / Ctrl, matching `Board.tsx`.
- Premoves: `premoves` + `player`/fixed `Movable` for Standard & Chess960
  (`supports_premoves`); empty-board `premove_targets`, one queued `Premove`,
  right-click cancel, `take_ready_premove()` resolves when the turn returns or
  clears when blocked.
- Annotations: right-drag arrow / right-click circle, same brush removes,
  different brush recolours; `ShapeList<32>` user + `ShapeList<64>` overlay,
  `overlay_arrow_at` hit testing and `click_arrow`/`pointer_down_at`
  click-to-play engine arrows (`click_arrows`).
- Variant extras: Atomic `atomic_blast_squares` / `atomic_blast_for_move` and
  automatic `explosion()` on capture, Three-check counters, KOTH centre /
  Racing Kings eighth-rank goals, Horde no-king handling, Chess960
  `board_target`/`castle_rook_to`/king-takes-rook and rook destinations,
  Antichess forced captures/no-check highlight/king promotion.
- `force_en_passant` restricts effective `dest_mask`/active dests to the legal
  en-passant target exactly like `forceEnPassant` in `Board.tsx`.
- `LastMove::from_move` records drops (no `from`) and both castling rook
  squares; `last_move_highlighted` respects `move-highlight` and editing.

### Animation (`animation.rs`)
- `AnimationSpeed::{None, Fast, Normal, Slow}` maps `piece-animation` to
  0/120/200/400 ms; `AnimationSettings::effective_duration_ms` applies the
  board `animation.enabled` override, editor suppression and chessground's
  70 ms cutoff.
- `compute_plan(previous, current)` ports chessground `anim.ts::computePlan`:
  nearest same-colour/role moves (castling animates king + rook), promotions
  fade the pawn, captures leave fading ghosts; fixed-capacity `AnimationPlan`.
- `BoardModel::animation_plan()`, `animation_serial()`,
  `animation_duration_ms()`; dragging cancels an animation for the dragged
  piece (`cancel_pointer`/drag start clears plans on input changes).
- `ExplosionState` models Atomic's two 120 ms stages (`EXPLOSION_STAGE_MS`,
  `EXPLOSION_TOTAL_MS`), started by `apply_move`/`explode`, advanced by
  `advance_explosion()` and cleared by `clear_explosion()`.

### Position Setup / free editing (`editing.rs`)
- `EditBoard` implements `BoardEditor`/`PositionSetup` free placement:
  palette piece placement (`select_edit_piece`/`toggle_edit_piece`), free
  click-click or drag movement replacing occupants without changing turn,
  delete-on-drop-off (all variants except Crazyhouse), and Crazyhouse pocket
  editing (`add_pocket_piece`, `remove_pocket_piece`,
  `move_piece_to_pocket`).
- `edited_fen(original_fen)` preserves turn/castling/en-passant/clocks suffix
  from `Board.tsx::setBoardFen` and emits Crazyhouse `[...]` pockets; the model
  exposes `edit_fen()`, `edit_revision()`, `edit_board()`. GPUI emits
  `BoardEvent::PositionEdited(fen)` when the revision changes.
- Editing still allows right-click arrows/circles; last-move/goal highlights and
  animation are suppressed in editing mode.

### Material (`material.rs`)
- `MaterialDiff::from_position` / `from_board` ports `getMaterialDiff(fen)`:
  per-role signed difference, `whiteCaptured`, `blackCaptured`, and
  pawn=1/knight=bishop=3/rook=5/queen=9 `diff` plus leader.
- `MaterialDisplayMode::{Diff, All, None}` parses `material-display`;
  `MaterialDiff::row(mode, color)` / `BoardModel::material_row` port
  `ShowMaterial.tsx` visibility (white/black ahead rules, early-return, lead
  `+N`).

### Texture, colours and assets (`texture.rs`, `style.rs`)
- `TexturePalette::new(base)` matches `ColorPickers.tsx::squareTextureDefs`
  mixes (dark/deep tint, highlights, dull base/shade, metallic colours,
  bevels) for all eight textures; `BoardPalette::square_paint` exposes
  `top/mid/bottom`, sheen and bevel colours.
- `GrainMask` decodes `public/board-textures/*.png` style masks
  (`(R-128)/128`, 100x100 RGBA input); `apply_dynamic_grain` is an exact port
  of `boardTextures.ts::applyDynamicGrain` including per-texture strengths
  (wood 58, marble 62, leather 52, metallic 46, linen 34), deterministic
  `(col*7 + row*13) % 8` flip/rotate orientation, luminance scales and metallic
  existing-pixel blending; `grain_orientation`/`grain_strength` are exposed too.
- `BoardFace::{Image, Custom}` + `CustomBoardColors` cover 2D/3D presets and
  custom colours/textures. `board_coordinate_colors(file)` ports all entries in
  `Chessground.tsx::BOARD_COORDINATE_COLORS`; custom faces use
  `coord_color_for_square` (relative luminance > 0.45) from `ColorPickers.tsx`.
- Public asset paths matching v0.3.3 `public`:
  `/board*`, `/board-3d*` (+ `.thumbnail.` bitmaps, SVG reuses itself),
  `/pieces/<set>.css`, `/pieces-3d/<set>.css`, `/board-textures/{wood,marble,`
  `leather,metallic,linen}.png`; `BOARD_IMAGES_2D/3D`, `PIECE_SETS_2D/3D`,
  `normalize_*`, `is_custom_piece_set_id`, piece CSS selectors/stems/glyphs.

### Geometry and 3D (`geometry.rs`, `style.rs`)
- `BoardGeometry` supports both square 2D and rectangular 3D boards
  (`new_with_aspect`, `new_rect`): `size` width, `height` 91% width for 3D
  (`BOARD_3D_ASPECT_RATIO`), separate cell width/height, half-open hit testing,
  arrow centre/band hit testing, device-pixel board snapping.
- 3D constants from CSS: board artwork top `-0.7307%` / height `103.2%`, piece
  sprite rectangle `left -1.85% / top -9.1% / width 16.741% / height 23.563%`,
  files coordinate bottom `2%`, `piece_z_index` equivalent to
  `addPieceZIndex` (paint order front-to-back on both orientations).

## GPUI layer (`gpui_board.rs`, `gpui-ui` feature)

`BoardView::new(id, position)` plus `with_style`, `with_options`,
`with_piece_provider`, `with_board_image`, `with_max_side`; setters for
position/style/options/flip/overlay shapes/provider/image. Emits
`BoardEvent::{Moved, PremoveChanged, AnnotationsChanged, PositionEdited(String),
ScrollStep(bool)}`.

- Rendering: Aero tokens/palette, 3-band square gradients + texture sheen +
  bevels, optional app-supplied board image (3D pseudo-element geometry), inside
  / all-squares / outside coordinates (3D files bottom offset), last-move,
  goal, selected, premove, check, legal dots/rings, 3D sprite rectangles in
  back-to-front paint order, fading capture ghosts, animated piece moves
  (`Animation::new(duration).with_easing(ease_out_quint)` keyed without
  per-frame string allocation), drag ghost, promotion overlay, Crazyhouse
  pocket rail (active/selected/count, editing click removes), material strip
  (`BoardView::material_strip` / `material_strip_stored`) with per-role
  overlapping images and allocation-free `+N` digits.
- Input: square hit testing on rectangular/squarish bounds, click/drag/both,
  engine-arrow click-to-play through `pointer_down_at`, editing
  placement/free movement/drop-off/pocket drops (pocket bounds captured in
  prepaint), scroll wheel -> `ScrollStep` when `scroll_through_moves`.
- Layout: board width snaps to whole device-pixel cells from the measured
  column (minus Crazyhouse rail/gutter), height derives from `BoardFace::
  aspect_ratio()` (square 2D, 91% 3D), high-DPI logical pixels + 1-device-px
  border only in 2D.
- Assets: no binaries embedded. Supply a `SharedString` board image path and a
  `PieceProvider` (`TablePieceProvider` holds 12 pre-resolved sources, e.g.
  parsed once from `/pieces/<set>.css` like `BoardGalleries.pieceImagesFromCss`
  or custom set data URLs). Missing images use the glyph-disc fallback.

## Tests (by inspection – nothing was compiled/run)
- `model.rs`: all 9 variants, start metadata, click/drag/both, movable/read-only,
  check/checkmate, promotion flows (default auto-queen true, Ctrl, cancel,
  orientation order, Antichess king), Crazyhouse pockets/drops/promoted capture,
  Chess960 castling destinations/last move, premoves, annotations, forced en
  passant, engine-arrow click-to-play, animation plans/capture/atomic blast,
  editing free placement/drag/delete/pockets/FEN, material rows, last move.
- `animation.rs`: speed durations/cutoff, simple/castling/capture/promotion
  plans, explosion stages.
- `editing.rs`: placement/replacement, free moves, FEN suffix preservation,
  Crazyhouse pocket add/remove/board-to-pocket/FEN.
- `material.rs`: exact `getMaterialDiff` counts/diff, diff vs all vs none rows,
  white/black lead and captured pieces.
- `texture.rs`: luminance/coordinate contrast, texture palette mixes, grain
  strengths/orientation/exact non-metallic + metallic tinting.
- `style.rs`: presets/paths/3D metadata, preset + custom coordinate colours,
  palettes, texture sheen, scaling.
- `shapes.rs`: brushes, toggling/recolour/capacity/clear.
- `geometry.rs`: both orientations, edges, snapping, arrows, 3D rectangular
  geometry and z-order.

## Remaining integration notes
- The GPUI layer is not compiled in this pass (`gpui-ui` requires fetching the
  pinned GPUI snapshot); API usage mirrors Fast’s board and `gpui_ui.rs`.
- Exact grain masks still need the app to decode the five PNGs into
  `GrainMask::from_rgba` and upload tinted squares; the pure tinting math,
  texture shading values and asset paths are complete here. Similarly the
  `board-textures` CSS/SVG pattern defs are represented by `TexturePalette`
  stops/sheens rather than embedding generated SVG strings.
- `BoardControls`' screenshot/print/tab actions and `PositionSetupGuard` engine
  suspension remain screen/app concerns; the board model provides screenshot-
  ready geometry, editing FEN events, and clear/annotation hooks.
