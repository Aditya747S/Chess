//! Pure bounded virtual-list window math. Rendering only receives the visible
//! range plus a small bounded overscan, never the whole collection.

/// Default number of rows rendered above/below the viewport for smooth scroll.
pub const DEFAULT_OVERSCAN: usize = 4;
/// Hard cap on overscan so a bad caller cannot allocate an unbounded window.
pub const MAX_OVERSCAN: usize = 32;

/// Inclusive-exclusive row range visible in a virtualized viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VirtualListWindow {
    pub start: usize,
    pub end: usize,
    pub total: usize,
    /// First fully/partially visible row before overscan.
    pub visible_start: usize,
    /// One past the last visible row before overscan.
    pub visible_end: usize,
}

impl VirtualListWindow {
    pub const fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        self.start..self.end
    }

    pub fn contains(&self, index: usize) -> bool {
        index >= self.start && index < self.end
    }
}

/// Computes the bounded row window for a fixed-row-height list.
///
/// Invalid geometry (non-finite/zero row height or viewport) yields an empty
/// window. Negative scroll offsets clamp to zero, scroll offsets past the end
/// clamp to the last rows.
pub fn virtual_list_window(
    total_rows: usize,
    scroll_offset: f32,
    viewport_height: f32,
    row_height: f32,
    overscan: usize,
) -> VirtualListWindow {
    if total_rows == 0 || !row_height.is_finite() || row_height <= 0.0 {
        return VirtualListWindow {
            start: 0,
            end: 0,
            total: total_rows,
            visible_start: 0,
            visible_end: 0,
        };
    }
    let offset = if scroll_offset.is_finite() {
        scroll_offset.max(0.0)
    } else {
        0.0
    };
    let viewport = if viewport_height.is_finite() {
        viewport_height.max(0.0)
    } else {
        0.0
    };
    let overscan = overscan.min(MAX_OVERSCAN);

    let first_visible = (offset / row_height).floor() as usize;
    let first_visible = first_visible.min(total_rows.saturating_sub(1));
    let visible_rows = if viewport <= 0.0 {
        1usize
    } else {
        (viewport / row_height).ceil().max(1.0) as usize
    };
    let visible_end = first_visible
        .saturating_add(visible_rows)
        .min(total_rows);
    let start = first_visible.saturating_sub(overscan);
    let end = visible_end.saturating_add(overscan).min(total_rows);
    VirtualListWindow {
        start,
        end,
        total: total_rows,
        visible_start: first_visible,
        visible_end,
    }
}

/// Returns only the visible slice of a collection (for simple non-GPUI or
/// custom-scrolled lists). No allocation.
pub fn visible_slice<'a, T>(
    items: &'a [T],
    scroll_offset: f32,
    viewport_height: f32,
    row_height: f32,
    overscan: usize,
) -> &'a [T] {
    let window = virtual_list_window(
        items.len(),
        scroll_offset,
        viewport_height,
        row_height,
        overscan,
    );
    items.get(window.range()).unwrap_or(&[])
}

/// Variable-row-height virtual window matching the current app's virtualized
/// engine logs / game selector (`@tanstack/react-virtual` style). `row_offsets`
/// is a monotonically increasing prefix array of row starts plus final total
/// height (length = rows + 1). Returns the bounded visible row range.
pub fn virtual_list_window_variable(
    row_offsets: &[f32],
    scroll_offset: f32,
    viewport_height: f32,
    overscan: usize,
) -> VirtualListWindow {
    if row_offsets.len() < 2 {
        return VirtualListWindow::default();
    }
    let total_rows = row_offsets.len() - 1;
    let final_offset = row_offsets[total_rows];
    if !final_offset.is_finite() || final_offset <= 0.0 {
        return VirtualListWindow::default();
    }
    let offset = if scroll_offset.is_finite() {
        scroll_offset.clamp(0.0, final_offset)
    } else {
        0.0
    };
    let viewport = if viewport_height.is_finite() {
        viewport_height.max(0.0)
    } else {
        0.0
    };
    let overscan = overscan.min(MAX_OVERSCAN);
    // First row whose end > offset.
    let visible_start = row_offsets
        .partition_point(|start| *start <= offset)
        .saturating_sub(1)
        .min(total_rows - 1);
    let bottom = offset + viewport;
    let visible_end = if viewport <= 0.0 {
        (visible_start + 1).min(total_rows)
    } else {
        row_offsets
            .partition_point(|start| *start < bottom)
            .max(visible_start + 1)
            .min(total_rows)
    };
    let start = visible_start.saturating_sub(overscan);
    let end = visible_end.saturating_add(overscan).min(total_rows);
    VirtualListWindow {
        start,
        end,
        total: total_rows,
        visible_start,
        visible_end,
    }
}

/// Total scrollable height for a fixed-row-height virtual list.
pub fn virtual_content_height(total_rows: usize, row_height: f32) -> f32 {
    if !row_height.is_finite() || row_height <= 0.0 || total_rows == 0 {
        0.0
    } else {
        total_rows as f32 * row_height
    }
}

/// Vertical offset of one row, used for spacer/window positioning.
pub fn virtual_row_offset(index: usize, row_height: f32) -> f32 {
    if !row_height.is_finite() || row_height <= 0.0 {
        0.0
    } else {
        index as f32 * row_height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_stays_bounded_and_clamped() {
        let empty = virtual_list_window(0, 0.0, 400.0, 20.0, 4);
        assert!(empty.is_empty());
        assert!(!empty.contains(0));

        let start = virtual_list_window(1000, 0.0, 200.0, 20.0, 2);
        assert_eq!(start.start, 0);
        assert_eq!(start.end, 12); // 10 visible + 2 overscan
        assert_eq!(start.visible_start, 0);
        assert_eq!(start.visible_end, 10);
        assert!(start.len() <= 12);

        let middle = virtual_list_window(1000, 205.0, 200.0, 20.0, 2);
        assert_eq!(middle.visible_start, 10);
        assert_eq!(middle.visible_end, 20);
        assert_eq!(middle.start, 8);
        assert_eq!(middle.end, 22);
        assert_eq!(middle.range(), 8..22);
        assert!(middle.contains(8));
        assert!(!middle.contains(7));
        assert!(!middle.contains(22));

        let end = virtual_list_window(1000, 100_000.0, 200.0, 20.0, 5);
        assert_eq!(end.end, 1000);
        assert_eq!(end.visible_start, 999);
        assert_eq!(end.visible_end, 1000);
        assert_eq!(end.start, 994);

        // Overscan is capped.
        let capped = virtual_list_window(1000, 5_000.0, 200.0, 20.0, 10_000);
        assert_eq!(capped.len(), 10 + MAX_OVERSCAN * 2);
    }

    #[test]
    fn invalid_geometry_and_negative_scroll_are_safe() {
        assert!(virtual_list_window(50, 0.0, 100.0, 0.0, 2).is_empty());
        assert!(virtual_list_window(50, 0.0, 100.0, f32::NAN, 2).is_empty());
        let negative = virtual_list_window(50, -300.0, 100.0, 20.0, 0);
        assert_eq!(negative.start, 0);
        assert_eq!(negative.visible_start, 0);
        assert_eq!(negative.visible_end, 5);

        let nan_scroll = virtual_list_window(50, f32::NAN, 100.0, 20.0, 0);
        assert_eq!(nan_scroll.start, 0);
        let tiny = virtual_list_window(50, 10.0, 1.0, 20.0, 1);
        assert!(tiny.len() >= 1);
        assert!(tiny.end <= 50);
        assert_eq!(virtual_content_height(50, 20.0), 1000.0);
        assert_eq!(virtual_content_height(50, 0.0), 0.0);
        assert_eq!(virtual_row_offset(3, 20.0), 60.0);
        assert_eq!(virtual_row_offset(3, f32::NAN), 0.0);
    }

    #[test]
    fn visible_slice_never_returns_more_than_the_window() {
        let items: Vec<u32> = (0..500).collect();
        let slice = visible_slice(&items, 1_000.0, 160.0, 20.0, 2);
        assert!(!slice.is_empty());
        assert_eq!(slice[0], 48);
        assert_eq!(*slice.last().unwrap(), 59);
        assert!(slice.len() <= 16);

        // Large collections only touch the viewport range.
        let huge_window = virtual_list_window(10_000_000, 5_000_000.0, 600.0, 24.0, 4);
        assert!(huge_window.len() <= 34);
        assert!(visible_slice(&items, 0.0, 0.0, 20.0, 0).len() <= 1);
    }

    #[test]
    fn variable_height_window_matches_prefix_offsets() {
        // Rows: 20, 40, 60, 80 -> offsets [0,20,60,120,200]
        let offsets = [0.0, 20.0, 60.0, 120.0, 200.0];
        let at_start = virtual_list_window_variable(&offsets, 0.0, 50.0, 0);
        assert_eq!(at_start.visible_start, 0);
        assert_eq!(at_start.visible_end, 2); // rows 0 (0-20), 1 (20-60)
        let mid = virtual_list_window_variable(&offsets, 70.0, 60.0, 1);
        assert_eq!(mid.visible_start, 2);
        assert_eq!(mid.visible_end, 4);
        assert_eq!(mid.start, 1);
        assert_eq!(mid.end, 4);
        let end = virtual_list_window_variable(&offsets, 100_000.0, 100.0, 2);
        assert_eq!(end.end, 4);
        assert_eq!(end.visible_start, 3);
        assert!(virtual_list_window_variable(&offsets[..1], 0.0, 100.0, 2).is_empty());
        assert!(virtual_list_window_variable(&[0.0, 0.0], 0.0, 100.0, 2).is_empty());
    }
}
