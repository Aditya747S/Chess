//! Pure drag/reorder helpers matching v0.3.3 pointer-drag details:
//! `DirectoryTree` 8px start threshold and click suppression, plus list/tab
//! reorder indices for react-dnd-style vertical/horizontal lists.

/// `DRAG_START_THRESHOLD_PX` from DirectoryTree.tsx.
pub const DRAG_START_THRESHOLD_PX: f32 = 8.0;

/// Euclidean distance check for starting a drag gesture.
pub fn exceeds_drag_threshold(start_x: f32, start_y: f32, x: f32, y: f32) -> bool {
    let dx = x - start_x;
    let dy = y - start_y;
    dx.is_finite() && dy.is_finite() && (dx * dx + dy * dy).sqrt() >= DRAG_START_THRESHOLD_PX
}

/// Computes the target insertion index after moving `from` across drop slot
/// `slot` (`0..=len`). Returns `None` for a no-op (same slot). Used by tab and
/// list reorder drag/drop.
pub fn reorder_insert_index(from: usize, slot: usize, len: usize) -> Option<usize> {
    if len == 0 || from >= len {
        return None;
    }
    let slot = slot.min(len);
    if slot == from || slot == from + 1 {
        return None;
    }
    if slot > from {
        Some(slot - 1)
    } else {
        Some(slot)
    }
}

/// Moves an item within a slice to `insert_index` (index after removal).
pub fn reorder_move<T>(items: &mut Vec<T>, from: usize, insert_index: usize) -> bool {
    if items.is_empty() || from >= items.len() {
        return false;
    }
    let insert_index = insert_index.min(items.len().saturating_sub(1));
    if from == insert_index {
        return false;
    }
    let item = items.remove(from);
    items.insert(insert_index, item);
    true
}

/// Hover/drag-over index for a vertical/horizontal list based on pointer
/// position relative to the container start and item extent.
pub fn drop_slot(pointer: f32, container_start: f32, item_extent: f32, len: usize) -> usize {
    if len == 0 || !item_extent.is_finite() || item_extent <= 0.0 {
        return 0;
    }
    let offset = (pointer - container_start).max(0.0);
    ((offset / item_extent).floor() as usize).min(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_threshold_matches_directory_tree() {
        assert_eq!(DRAG_START_THRESHOLD_PX, 8.0);
        assert!(!exceeds_drag_threshold(0.0, 0.0, 3.0, 4.0)); // 5 < 8
        assert!(exceeds_drag_threshold(0.0, 0.0, 6.0, 6.0)); // ~8.49 >= 8
        assert!(!exceeds_drag_threshold(0.0, 0.0, f32::NAN, 1.0));
    }

    #[test]
    fn reorder_slots_and_moves_are_stable() {
        assert_eq!(reorder_insert_index(0, 0, 3), None);
        assert_eq!(reorder_insert_index(0, 1, 3), None);
        assert_eq!(reorder_insert_index(0, 2, 3), Some(1));
        assert_eq!(reorder_insert_index(2, 0, 3), Some(0));
        assert_eq!(reorder_insert_index(1, 2, 3), None);
        assert_eq!(reorder_insert_index(1, 3, 3), Some(2));
        assert_eq!(reorder_insert_index(0, 0, 0), None);
        let mut items = vec![0, 1, 2, 3];
        assert!(reorder_move(&mut items, 0, 2));
        assert_eq!(items, vec![1, 2, 0, 3]);
        assert!(!reorder_move(&mut items, 1, 1));
        assert!(!reorder_move(&mut items, 9, 0));
        assert_eq!(drop_slot(0.0, 0.0, 20.0, 3), 0);
        assert_eq!(drop_slot(45.0, 0.0, 20.0, 3), 2);
        assert_eq!(drop_slot(500.0, 0.0, 20.0, 3), 3);
        assert_eq!(drop_slot(10.0, 0.0, 0.0, 3), 0);
    }
}
