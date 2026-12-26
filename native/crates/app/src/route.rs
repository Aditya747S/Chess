//! Route and navigation modes matching the v0.3.3 TanStack routes.

use std::fmt;

/// One top-level page or the workbench board root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// `/` — the workbench board root.
    Workbench,
    Accounts,
    /// `/databases` — list; the router redirects to the active database detail
    /// when one is selected (`routes/databases/index.tsx`).
    Databases,
    DatabaseDetail { database_id: String },
    Engines { selected: Option<usize> },
    Files,
    Settings,
}

impl Default for Route {
    fn default() -> Self {
        Self::Workbench
    }
}

impl Route {
    /// Parses a path (optionally including `?query`) into a route. Unknown
    /// paths fall back to the workbench root.
    pub fn from_path(path_with_query: &str) -> Self {
        let (path, query) = match path_with_query.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (path_with_query, None),
        };
        let trimmed = path.trim_end_matches('/');
        if trimmed.is_empty() || trimmed == "/" {
            return Self::Workbench;
        }
        let trimmed = trimmed.strip_prefix('/').unwrap_or(trimmed);
        let mut segments = trimmed.split('/');
        let Some(first) = segments.next() else {
            return Self::Workbench;
        };
        match first {
            "accounts" if segments.next().is_none() => Self::Accounts,
            "databases" => match segments.next() {
                Some(id) if !id.is_empty() => Self::DatabaseDetail {
                    database_id: id.to_owned(),
                },
                _ => Self::Databases,
            },
            "engines" if segments.next().is_none() => Self::Engines {
                selected: parse_selected_query(query),
            },
            "files" if segments.next().is_none() => Self::Files,
            "settings" if segments.next().is_none() => Self::Settings,
            _ => Self::Workbench,
        }
    }

    /// Path + query string for the route.
    pub fn to_path(&self) -> String {
        match self {
            Self::Workbench => "/".to_owned(),
            Self::Accounts => "/accounts".to_owned(),
            Self::Databases => "/databases".to_owned(),
            Self::DatabaseDetail { database_id } => format!("/databases/{database_id}"),
            Self::Engines { selected: None } => "/engines".to_owned(),
            Self::Engines {
                selected: Some(selected),
            } => format!("/engines?selected={selected}"),
            Self::Files => "/files".to_owned(),
            Self::Settings => "/settings".to_owned(),
        }
    }

    /// True only on the board root (the board stays mounted behind page panes
    /// in v0.3.3, but is inert when a page route is open).
    pub fn is_board_route(&self) -> bool {
        matches!(self, Self::Workbench)
    }

    pub fn is_settings(&self) -> bool {
        matches!(self, Self::Settings)
    }

    pub fn label_key(&self) -> &'static str {
        crate::shell_model::page_title_key(self)
    }

    /// The target of `/databases` when the router checks the active database
    /// view store: detail redirect takes precedence over the list.
    pub fn databases_destination(active_database: Option<&str>) -> Self {
        match active_database.filter(|title| !title.is_empty()) {
            Some(title) => Self::DatabaseDetail {
                database_id: title.to_owned(),
            },
            None => Self::Databases,
        }
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_path())
    }
}

fn parse_selected_query(query: Option<&str>) -> Option<usize> {
    let query = query?;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == "selected" {
            return value.parse::<usize>().ok();
        }
    }
    None
}

/// Minimal navigation holder. History is intentionally not kept here; the
/// router/window layer owns that if it is needed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Navigation {
    pub route: Route,
}

impl Navigation {
    pub fn new(route: Route) -> Self {
        Self { route }
    }

    pub fn navigate(&mut self, route: Route) -> &Route {
        self.route = route;
        &self.route
    }

    /// Opens `/databases` with the v0.3.3 redirect to the active database.
    pub fn open_databases(&mut self, active_database: Option<&str>) -> &Route {
        self.navigate(Route::databases_destination(active_database))
    }

    pub fn is_board_route(&self) -> bool {
        self.route.is_board_route()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_round_trip_paths_and_queries() {
        for route in [
            Route::Workbench,
            Route::Accounts,
            Route::Databases,
            Route::DatabaseDetail {
                database_id: "My Games".to_owned(),
            },
            Route::Engines { selected: None },
            Route::Engines { selected: Some(4) },
            Route::Files,
            Route::Settings,
        ] {
            assert_eq!(Route::from_path(&route.to_path()), route, "{route:?}");
        }
        assert_eq!(Route::from_path(""), Route::Workbench);
        assert_eq!(Route::from_path("/unknown"), Route::Workbench);
        assert_eq!(Route::from_path("/accounts/extra"), Route::Workbench);
        assert_eq!(
            Route::from_path("/databases/a/b"),
            Route::DatabaseDetail {
                database_id: "a".to_owned()
            }
        );
    }

    #[test]
    fn databases_route_redirects_to_active_database() {
        assert_eq!(Route::databases_destination(None), Route::Databases);
        assert_eq!(Route::databases_destination(Some("")), Route::Databases);
        assert_eq!(
            Route::databases_destination(Some("Lichess")),
            Route::DatabaseDetail {
                database_id: "Lichess".to_owned()
            }
        );
        let mut nav = Navigation::default();
        assert!(nav.is_board_route());
        nav.navigate(Route::Settings);
        assert!(!nav.is_board_route());
        nav.open_databases(Some("Lichess"));
        assert_eq!(
            nav.route,
            Route::DatabaseDetail {
                database_id: "Lichess".to_owned()
            }
        );
    }
}
