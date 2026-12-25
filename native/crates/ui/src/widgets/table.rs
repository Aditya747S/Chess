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
