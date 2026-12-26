//! Pure table column policies and sort state helpers.

use crate::metrics::{
    LayoutMetrics, ResolvedTableLayout, TableColumnPolicy, resolve_table_layout,
};
use crate::typography::TextRole;

/// Which way a table column is sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

impl SortDirection {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }

    pub const fn arrow(self) -> &'static str {
        match self {
            Self::Ascending => "▲",
            Self::Descending => "▼",
        }
    }
}

/// Current sort column/direction for a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SortState {
    pub column: Option<usize>,
    pub direction: SortDirection,
}

impl SortState {
    pub const fn new() -> Self {
        Self {
            column: None,
            direction: SortDirection::Ascending,
        }
    }

    pub const fn sorted_by(column: usize, direction: SortDirection) -> Self {
        Self {
            column: Some(column),
            direction,
        }
    }

    /// Clicking the active column flips its direction; a new column starts
    /// ascending.
    pub fn toggle(mut self, column: usize) -> Self {
        if self.column == Some(column) {
            self.direction = self.direction.toggle();
        } else {
            self.column = Some(column);
            self.direction = SortDirection::Ascending;
        }
        self
    }

    pub fn for_column(self, column: usize) -> Option<SortDirection> {
        (self.column == Some(column)).then_some(self.direction)
    }
}

/// A localized table column description used to create its policy.
#[derive(Clone, Copy, Debug)]
pub struct TableColumnSpec<'a> {
    pub role: TextRole,
    pub header: &'a str,
    /// Header or representative cell sample used to size the column.
    pub sample: &'a str,
    /// Locale/text expansion factor (use `TextExpansion::for_locale`).
    pub expansion: f32,
    pub numeric: bool,
    /// Optional floor applied to flexible text columns.
    pub min_width: Option<f32>,
}

impl<'a> TableColumnSpec<'a> {
    pub fn text(
        role: TextRole,
        header: &'a str,
        sample: &'a str,
        expansion: f32,
    ) -> Self {
        Self {
            role,
            header,
            sample,
            expansion,
            numeric: false,
            min_width: None,
        }
    }

    pub fn numeric(role: TextRole, header: &'a str, sample: &'a str) -> Self {
        Self {
            role,
            header,
            sample,
            expansion: 1.0,
            numeric: true,
            min_width: None,
        }
    }

    pub const fn min_width(mut self, min_width: f32) -> Self {
        self.min_width = Some(min_width);
        self
    }
}

/// Builds a [`TableColumnPolicy`] from a column spec. Numeric columns stay
/// fixed-width with no wrap; text columns flex and wrap with tooltip support.
pub fn column_policy(metrics: &LayoutMetrics, spec: &TableColumnSpec) -> TableColumnPolicy {
    let policy = if spec.numeric {
        metrics.table_numeric_column(spec.role, spec.header, spec.sample)
    } else {
        metrics.table_text_column(spec.role, spec.sample, spec.expansion)
    };
    match spec.min_width {
        Some(min) if !spec.numeric => policy.with_min_width(min),
        _ => policy,
    }
}

/// Resolves table columns into pixel widths without tightening numeric cells.
pub fn resolve_columns(
    metrics: &LayoutMetrics,
    columns: &[TableColumnSpec],
    available_width: f32,
    column_gap: f32,
) -> ResolvedTableLayout {
    let policies: Vec<TableColumnPolicy> = columns
        .iter()
        .map(|spec| column_policy(metrics, spec))
        .collect();
    resolve_table_layout(&policies, available_width, column_gap)
}

/// Pagination math matching mantine-datatable page controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaginationState {
    pub page: usize,
    pub page_size: usize,
    pub total_records: usize,
}

impl PaginationState {
    pub fn new(page: usize, page_size: usize, total_records: usize) -> Self {
        let page_size = page_size.max(1);
        let pages = Self::page_count_for(total_records, page_size).max(1);
        Self {
            page: page.clamp(1, pages),
            page_size,
            total_records,
        }
    }

    pub fn page_count_for(total_records: usize, page_size: usize) -> usize {
        let page_size = page_size.max(1);
        total_records.div_ceil(page_size)
    }

    pub fn page_count(self) -> usize {
        Self::page_count_for(self.total_records, self.page_size).max(1)
    }

    pub fn first_record(self) -> usize {
        if self.total_records == 0 {
            0
        } else {
            (self.page - 1) * self.page_size + 1
        }
    }

    pub fn last_record(self) -> usize {
        if self.total_records == 0 {
            0
        } else {
            (self.page * self.page_size).min(self.total_records)
        }
    }

    pub fn records_range(self) -> std::ops::Range<usize> {
        let start = ((self.page - 1) * self.page_size).min(self.total_records);
        let end = (start + self.page_size).min(self.total_records);
        start..end
    }

    pub fn with_page(self, page: usize) -> Self {
        Self::new(page, self.page_size, self.total_records)
    }

    pub fn with_page_size(self, page_size: usize) -> Self {
        // Changing page size resets to page 1 in the current database view.
        Self::new(1, page_size, self.total_records)
    }

    pub fn page_indices(self, max_buttons: usize) -> Vec<usize> {
        let count = self.page_count();
        let max_buttons = max_buttons.max(1).min(count);
        if count <= max_buttons {
            return (1..=count).collect();
        }
        let half = max_buttons / 2;
        let start = if self.page <= half + 1 {
            1
        } else if self.page + (max_buttons - half - 1) >= count {
            count - max_buttons + 1
        } else {
            self.page - half
        };
        (start..start + max_buttons).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::resolve_table_layout;
    use crate::typography::FontScale;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "expected {b}, got {a}");
    }

    #[test]
    fn sort_toggle_flips_active_and_resets_new_column() {
        let state = SortState::new();
        assert_eq!(state.column, None);
        let state = state.toggle(1);
        assert_eq!(state.for_column(1), Some(SortDirection::Ascending));
        let state = state.toggle(1);
        assert_eq!(state.for_column(1), Some(SortDirection::Descending));
        let state = state.toggle(2);
        assert_eq!(state.for_column(1), None);
        assert_eq!(state.for_column(2), Some(SortDirection::Ascending));
        assert_eq!(SortDirection::Ascending.arrow(), "▲");
        assert_eq!(SortDirection::Descending.arrow(), "▼");
    }

    #[test]
    fn numeric_columns_stay_fixed_and_text_columns_flex() {
        let metrics = LayoutMetrics::from_scale(FontScale::new(100));
        let specs = [
            TableColumnSpec::text(TextRole::Body, "Opponent", "A very long localized player name", 1.5),
            TableColumnSpec::numeric(TextRole::Body, "Elo", "2850"),
            TableColumnSpec::numeric(TextRole::Body, "Plies", "120"),
        ];
        let policies: Vec<_> = specs
            .iter()
            .map(|spec| column_policy(&metrics, spec))
            .collect();
        assert!(policies[0].wrap);
        assert!(!policies[0].numeric);
        assert_eq!(policies[0].min_width, 0.0);
        assert!(policies[1].fixed());
        assert!(policies[2].fixed());
        assert!(!policies[1].wrap);
        assert!(!policies[1].ellipsize);

        let layout = resolve_columns(&metrics, &specs, 700.0, metrics.spacing.sm);
        assert!(!layout.overflows);
        approx(layout.widths[1], policies[1].preferred_width);
        approx(layout.widths[2], policies[2].preferred_width);
        assert!(layout.widths[0] > 0.0);
        approx(
            layout.content_width,
            layout.widths.iter().sum::<f32>() + metrics.spacing.sm * 2.0,
        );

        // Too narrow: numeric columns never shrink; table reports overflow.
        let narrow = resolve_columns(
            &metrics,
            &specs,
            policies[1].preferred_width + policies[2].preferred_width + 1.0,
            metrics.spacing.sm,
        );
        assert!(narrow.overflows);
        approx(narrow.widths[1], policies[1].preferred_width);
        approx(narrow.widths[2], policies[2].preferred_width);
        assert_eq!(narrow.widths[0], 0.0);

        // Explicit minimum floor applies only to flexible text columns.
        let floored_specs = [
            TableColumnSpec::text(TextRole::Body, "Name", "N", 1.0).min_width(140.0),
            TableColumnSpec::numeric(TextRole::Body, "Elo", "2850").min_width(400.0),
        ];
        let floored_policies: Vec<_> = floored_specs
            .iter()
            .map(|spec| column_policy(&metrics, spec))
            .collect();
        assert_eq!(floored_policies[0].min_width, 140.0);
        assert!(floored_policies[1].preferred_width < 400.0);
        let layout = resolve_table_layout(&floored_policies, 500.0, metrics.spacing.sm);
        assert!(layout.widths[0] >= 140.0 - 1e-3);
    }

    #[test]
    fn pagination_clamps_pages_and_ranges() {
        let state = PaginationState::new(0, 25, 101);
        assert_eq!(state.page, 1);
        assert_eq!(state.page_count(), 5);
        assert_eq!(state.first_record(), 1);
        assert_eq!(state.last_record(), 25);
        assert_eq!(state.records_range(), 0..25);
        let last = state.with_page(99);
        assert_eq!(last.page, 5);
        assert_eq!(last.first_record(), 101);
        assert_eq!(last.last_record(), 101);
        assert_eq!(last.records_range(), 100..101);
        let resized = last.with_page_size(10);
        assert_eq!(resized.page, 1);
        assert_eq!(resized.page_count(), 11);
        let empty = PaginationState::new(3, 25, 0);
        assert_eq!(empty.page, 1);
        assert_eq!(empty.first_record(), 0);
        assert_eq!(empty.last_record(), 0);
        assert_eq!(empty.records_range(), 0..0);
        assert_eq!(state.page_indices(3), vec![1, 2, 3]);
        assert_eq!(PaginationState::new(5, 25, 101).page_indices(3), vec![3, 4, 5]);
        assert_eq!(PaginationState::new(1, 10, 100).page_indices(3), vec![1, 2, 3]);
        assert_eq!(PaginationState::new(5, 10, 100).page_indices(3), vec![4, 5, 6]);
        assert_eq!(PaginationState::new(1, 10, 20).page_indices(5), vec![1, 2]);
    }

    #[test]
    fn long_translations_expand_text_column_preferred_width() {
        let metrics = LayoutMetrics::from_scale(FontScale::new(100));
        let short = column_policy(
            &metrics,
            &TableColumnSpec::text(TextRole::Body, "Name", "Name", 1.0),
        );
        let expanded = column_policy(
            &metrics,
            &TableColumnSpec::text(
                TextRole::Body,
                "Name",
                "Name",
                crate::metrics::locale_text_expansion(crate::i18n::Locale::DeDe),
            ),
        );
        assert!(expanded.preferred_width > short.preferred_width);
    }
}
