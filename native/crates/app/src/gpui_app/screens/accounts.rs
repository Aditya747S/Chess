//! Accounts screen reading `sessions` from `platform::settings::LegacySettings`.
//! Sensitive fields (`lichess.accessToken`) are never logged or rendered.

use std::sync::Arc;

use serde_json;

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use online::download_options::{
    DOWNLOAD_SPEEDS, DownloadOptions, DownloadSpeed, chess_com_rules_to_variant_key,
    is_download_options_valid, lichess_perf_types,
};
use online::lichess::LichessAccount;
use platform::settings::LegacySettings;
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use super::{badge, card, empty_state, label, mono_row, muted, rgba, row, section_title, t};

// ---------------------------------------------------------------------------
// Backwards-compatible summary API (used by existing `hosts.rs` wiring)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct AccountSummary {
    pub player: Option<String>,
    pub lichess_username: Option<String>,
    pub chesscom_username: Option<String>,
    pub has_lichess_token: bool,
}

/// Extracts non-sensitive account display fields from the persisted `sessions`
/// localStorage key. Never exposes or clones `accessToken` bytes.
pub fn read_account_summaries(settings: &LegacySettings) -> Vec<AccountSummary> {
    let Some(value) = settings.get("sessions") else {
        return Vec::new();
    };
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .map(|entry| {
            let player = entry
                .get("player")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            let lichess = entry.get("lichess");
            let lichess_username = lichess
                .and_then(|l| l.get("username"))
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            let has_lichess_token = lichess
                .and_then(|l| l.get("accessToken"))
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.is_empty());
            let chesscom_username = entry
                .get("chessCom")
                .and_then(|c| c.get("username"))
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            AccountSummary {
                player,
                lichess_username,
                chesscom_username,
                has_lichess_token,
            }
        })
        .collect()
}

pub fn render_accounts_list(
    settings: &LegacySettings,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let accounts = read_account_summaries(settings);
    let mut panel = card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .pb(px(metrics.spacing.xs))
                .border_b_1()
                .border_color(rgba(tokens.border_subtle))
                .child(section_title(t("Workbench.Accounts"), tokens, scale))
                .child(soft_count_pill(accounts.len().to_string(), tokens, metrics, scale)),
        )
        .child(mono_row(
            tokens,
            metrics,
            t("Workbench.UserAccounts"),
            accounts.len().to_string(),
            scale,
        ));

    if accounts.is_empty() {
        return panel.child(calm_empty_panel(
            "Workbench.Accounts",
            "Workbench.UserAccounts",
            tokens,
            metrics,
            scale,
        ));
    }

    for account in accounts.iter().take(20) {
        let title = account
            .player
            .clone()
            .or_else(|| account.lichess_username.clone())
            .or_else(|| account.chesscom_username.clone())
            .unwrap_or_else(|| t("Workbench.Accounts"));
        let mut platforms: Vec<String> = Vec::new();
        if account.lichess_username.is_some() {
            platforms.push(t("Insights.LichessAccount"));
        }
        if account.chesscom_username.is_some() {
            platforms.push(t("Insights.ChessComAccount"));
        }
        panel = panel.child(row(tokens, metrics, title, platforms.join(" · "), scale));
    }
    panel
}

pub fn render_accounts_detail(
    settings: &LegacySettings,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let accounts = read_account_summaries(settings);
    let Some(first) = accounts.first() else {
        return card(tokens, metrics)
            .rounded(px(tokens.radii.lg))
            .border_aero(tokens.border_subtle)
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(calm_empty_panel(
                "Workbench.UserAccounts",
                "Workbench.Accounts",
                tokens,
                metrics,
                scale,
            ));
    };

    let mut detail = card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .pb(px(metrics.spacing.xs))
                .border_b_1()
                .border_color(rgba(tokens.border_subtle))
                .child(section_title(
                    first
                        .player
                        .clone()
                        .unwrap_or_else(|| t("Workbench.UserAccounts")),
                    tokens,
                    scale,
                )),
        );

    if let Some(username) = &first.lichess_username {
        detail = detail.child(row(
            tokens,
            metrics,
            t("Insights.LichessAccount"),
            username.clone(),
            scale,
        ));
        let token_badge = if first.has_lichess_token {
            badge(
                t("Home.Accounts.Authenticated"),
                tokens.success,
                tokens,
                metrics,
                scale,
            )
        } else {
            soft_count_pill(
                t("Home.Accounts.Casual"),
                tokens,
                metrics,
                scale,
            )
        };
        detail = detail.child(token_badge);
    }
    if let Some(username) = &first.chesscom_username {
        detail = detail.child(row(
            tokens,
            metrics,
            t("Insights.ChessComAccount"),
            username.clone(),
            scale,
        ));
    }
    detail.child(muted(t("Workbench.Accounts"), tokens, scale))
}

// ---------------------------------------------------------------------------
// v0.3.3 parity state, actions, and interactive renderers
// ---------------------------------------------------------------------------

pub type AccountsActionCallback = Arc<dyn Fn(AccountsAction) + 'static>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountPlatform {
    Lichess,
    ChessCom,
}

impl AccountPlatform {
    pub fn label(self) -> String {
        match self {
            Self::Lichess => t("Insights.LichessAccount"),
            Self::ChessCom => t("Insights.ChessComAccount"),
        }
    }

    pub fn short_label(self) -> String {
        match self {
            Self::Lichess => t("Insights.LichessAccount"),
            Self::ChessCom => t("Insights.ChessComAccount"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PersonalCardTab {
    #[default]
    Overview,
    Ratings,
    Openings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RatingDateRange {
    Days7,
    Days30,
    Days90,
    Year1,
    #[default]
    AllTime,
}

impl RatingDateRange {
    pub const ALL: [Self; 5] = [
        Self::Days7,
        Self::Days30,
        Self::Days90,
        Self::Year1,
        Self::AllTime,
    ];

    pub fn short_label(self) -> String {
        match self {
            Self::Days7 => "7d".to_owned(),
            Self::Days30 => "30d".to_owned(),
            Self::Days90 => "90d".to_owned(),
            Self::Year1 => t("Home.Personal.OneYear"),
            Self::AllTime => t("Home.Personal.AllTime"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountsModalKind {
    #[default]
    None,
    AddAccount,
    DownloadGames,
    ConfirmRemove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountRatingStat {
    pub label: String,
    pub value: u32,
    pub diff: i32,
}

/// Non-sensitive account card model. Never stores raw `accessToken`.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountCardEntry {
    pub id: String,
    pub player: String,
    pub platform: AccountPlatform,
    pub username: String,
    pub has_token: bool,
    pub stats: Vec<AccountRatingStat>,
    pub downloaded_games: u64,
    pub total_games: u64,
    pub last_update: String,
    pub download_progress: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityBucket {
    pub label: String,
    pub won: u32,
    pub draw: u32,
    pub lost: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RatingPoint {
    pub date_label: String,
    pub rating: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningMoveRow {
    pub san: String,
    pub opening_name: Option<String>,
    pub total: u32,
    pub won: u32,
    pub draw: u32,
    pub lost: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountModalDraft {
    pub player_alias: String,
    pub platform: AccountPlatform,
    pub username: String,
    pub use_oauth: bool,
    pub oauth_authenticated: bool,
}

impl Default for AccountModalDraft {
    fn default() -> Self {
        Self {
            player_alias: String::new(),
            platform: AccountPlatform::Lichess,
            username: String::new(),
            use_oauth: false,
            oauth_authenticated: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadGamesDraft {
    pub variants: Vec<String>,
    pub speeds: Vec<String>,
    pub rated: bool,
    pub casual: bool,
    pub from_date: String,
    pub to_date: String,
    pub progress: Option<f32>,
    pub is_downloading: bool,
}

impl Default for DownloadGamesDraft {
    fn default() -> Self {
        Self {
            variants: vec!["standard".to_owned()],
            speeds: vec![
                "bullet".to_owned(),
                "blitz".to_owned(),
                "rapid".to_owned(),
                "classical".to_owned(),
            ],
            rated: true,
            casual: true,
            from_date: String::new(),
            to_date: String::new(),
            progress: None,
            is_downloading: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AccountsUiState {
    pub selected_index: usize,
    pub active_tab: PersonalCardTab,
    pub website_filter: Option<AccountPlatform>,
    pub color_filter: String,
    pub time_control_filter: Option<String>,
    pub date_range: RatingDateRange,
    pub modal: AccountsModalKind,
    pub opening_history: Vec<String>,
    pub opening_is_white: bool,
    pub activity_monthly: bool,
    pub accounts: Vec<AccountCardEntry>,
    pub activity: Vec<ActivityBucket>,
    pub rating_points: Vec<RatingPoint>,
    pub opening_rows: Vec<OpeningMoveRow>,
    pub modal_draft: AccountModalDraft,
    pub download_draft: DownloadGamesDraft,
}

impl Default for AccountsUiState {
    fn default() -> Self {
        Self {
            selected_index: 0,
            active_tab: PersonalCardTab::Overview,
            website_filter: None,
            color_filter: "all".to_owned(),
            time_control_filter: None,
            date_range: RatingDateRange::AllTime,
            modal: AccountsModalKind::None,
            opening_history: Vec::new(),
            opening_is_white: true,
            activity_monthly: true,
            accounts: Vec::new(),
            activity: Vec::new(),
            rating_points: Vec::new(),
            opening_rows: Vec::new(),
            modal_draft: AccountModalDraft::default(),
            download_draft: DownloadGamesDraft::default(),
        }
    }
}

impl AccountsUiState {
    pub fn from_settings(settings: &LegacySettings) -> Self {
        Self {
            accounts: load_account_cards(settings),
            ..Self::default()
        }
    }

    pub fn selected_account(&self) -> Option<&AccountCardEntry> {
        self.accounts
            .get(self.selected_index)
            .or_else(|| self.accounts.first())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountsAction {
    SelectAccount(usize),
    OpenAddAccount,
    OpenDownloadGames(usize),
    OpenConfirmRemove(usize),
    CloseModal,
    RefreshAccount(usize),
    ConfirmRemove(usize),
    SwitchPersonalTab(PersonalCardTab),
    SetWebsiteFilter(Option<AccountPlatform>),
    SetColorFilter(String),
    SetTimeControlFilter(Option<String>),
    SetDateRange(RatingDateRange),
    ToggleActivityGranularity,
    OpenFideInfo,
    OpeningDrillIn(String),
    OpeningJumpTo(Option<usize>),
    OpeningSetColor(bool),
    SetModalPlatform(AccountPlatform),
    ToggleModalOAuth,
    SubmitAddAccount,
    ToggleDownloadVariant(String),
    ToggleDownloadSpeed(String),
    ToggleDownloadRated,
    ToggleDownloadCasual,
    SubmitDownloadGames,
}

/// Converts persisted `sessions` entries into non-sensitive `AccountCardEntry`
/// records. Raw `accessToken` strings are intentionally never stored or cloned.
pub fn load_account_cards(settings: &LegacySettings) -> Vec<AccountCardEntry> {
    let summaries = read_account_summaries(settings);
    let mut cards = Vec::new();
    for (idx, summary) in summaries.into_iter().enumerate() {
        let player = summary
            .player
            .clone()
            .or_else(|| summary.lichess_username.clone())
            .or_else(|| summary.chesscom_username.clone())
            .unwrap_or_else(|| t("Workbench.Accounts"));
        if let Some(username) = summary.lichess_username {
            cards.push(AccountCardEntry {
                id: format!("lichess-{idx}-{username}"),
                player: player.clone(),
                platform: AccountPlatform::Lichess,
                username,
                has_token: summary.has_lichess_token,
                stats: Vec::new(),
                downloaded_games: 0,
                total_games: 0,
                last_update: "—".to_owned(),
                download_progress: None,
            });
        }
        if let Some(username) = summary.chesscom_username {
            cards.push(AccountCardEntry {
                id: format!("chesscom-{idx}-{username}"),
                player,
                platform: AccountPlatform::ChessCom,
                username,
                has_token: false,
                stats: Vec::new(),
                downloaded_games: 0,
                total_games: 0,
                last_update: "—".to_owned(),
                download_progress: None,
            });
        }
    }
    cards
}

/// Converts a UI `DownloadGamesDraft` into `online::download_options::DownloadOptions`.
pub fn download_options_from_draft(draft: &DownloadGamesDraft) -> DownloadOptions {
    let variants = draft
        .variants
        .iter()
        .filter_map(|key| {
            chess_core::Variant::ALL
                .into_iter()
                .find(|variant| variant.key() == key.as_str())
        })
        .collect();
    let speeds = draft
        .speeds
        .iter()
        .filter_map(|key| DownloadSpeed::parse(key))
        .collect();
    DownloadOptions {
        variants,
        speeds,
        rated: draft.rated,
        casual: draft.casual,
        since: None,
        until: None,
    }
}

/// Returns the Lichess perf types implied by the current download modal draft.
pub fn download_perf_types(draft: &DownloadGamesDraft) -> Vec<String> {
    lichess_perf_types(&download_options_from_draft(draft))
}

/// Validates the current download modal draft using `online::download_options`.
pub fn is_download_draft_valid(draft: &DownloadGamesDraft) -> bool {
    is_download_options_valid(&download_options_from_draft(draft))
}

/// Converts a `LichessAccount` response's bullet/blitz/rapid/classical ratings
/// into account card stat rows.
pub fn rating_stats_from_lichess_account(account: &LichessAccount) -> Vec<AccountRatingStat> {
    account
        .rating_stats()
        .into_iter()
        .map(|stat| AccountRatingStat {
            label: stat.label,
            value: stat.value.max(0) as u32,
            diff: stat.diff.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        })
        .collect()
}

/// Maps a Chess.com API `rules` field to a `chess_core::Variant`.
pub fn chesscom_variant_for_rules(rules: &str) -> Option<chess_core::Variant> {
    chess_com_rules_to_variant_key(rules)
}

/// Applies account actions with real persistence/write-back. Host can delegate.
pub fn apply_accounts_action_full(
    state: &mut AccountsUiState,
    settings: &mut platform::settings::LegacySettings,
    action: AccountsAction,
) {
    match action.clone() {
        AccountsAction::SelectAccount(idx) => {
            if idx < state.accounts.len() { state.selected_index = idx; }
        }
        AccountsAction::OpenAddAccount => {
            state.modal_draft = AccountModalDraft::default();
            state.modal = AccountsModalKind::AddAccount;
        }
        AccountsAction::OpenDownloadGames(idx) => {
            if idx < state.accounts.len() { state.selected_index = idx; }
            state.download_draft = DownloadGamesDraft::default();
            state.modal = AccountsModalKind::DownloadGames;
        }
        AccountsAction::OpenConfirmRemove(idx) => {
            if idx < state.accounts.len() { state.selected_index = idx; }
            state.modal = AccountsModalKind::ConfirmRemove;
        }
        AccountsAction::CloseModal => state.modal = AccountsModalKind::None,
        AccountsAction::ConfirmRemove(idx) => {
            let mut sessions = settings.get("sessions").unwrap_or(serde_json::Value::Array(vec![]));
            crate::gpui_app::online_bridge::remove_session(&mut sessions, idx);
            settings.set("sessions".to_owned(), sessions);
            state.accounts = load_account_cards(settings);
            if state.selected_index >= state.accounts.len() { state.selected_index = state.accounts.len().saturating_sub(1); }
            state.modal = AccountsModalKind::None;
        }
        AccountsAction::SwitchPersonalTab(tab) => state.active_tab = tab,
        AccountsAction::SetWebsiteFilter(filter) => state.website_filter = filter,
        AccountsAction::SetColorFilter(color) => state.color_filter = color,
        AccountsAction::SetTimeControlFilter(tc) => state.time_control_filter = tc,
        AccountsAction::SetDateRange(range) => state.date_range = range,
        AccountsAction::ToggleActivityGranularity => state.activity_monthly = !state.activity_monthly,
        AccountsAction::OpeningDrillIn(san) => state.opening_history.push(san),
        AccountsAction::OpeningJumpTo(depth) => match depth { None => state.opening_history.clear(), Some(n) => state.opening_history.truncate(n.saturating_add(1)) },
        AccountsAction::OpeningSetColor(is_white) => state.opening_is_white = is_white,
        AccountsAction::SetModalPlatform(platform) => state.modal_draft.platform = platform,
        AccountsAction::ToggleModalOAuth => state.modal_draft.use_oauth = !state.modal_draft.use_oauth,
        AccountsAction::ToggleDownloadVariant(variant) => toggle_vec_item(&mut state.download_draft.variants, variant),
        AccountsAction::ToggleDownloadSpeed(speed) => toggle_vec_item(&mut state.download_draft.speeds, speed),
        AccountsAction::ToggleDownloadRated => state.download_draft.rated = !state.download_draft.rated,
        AccountsAction::ToggleDownloadCasual => state.download_draft.casual = !state.download_draft.casual,
        AccountsAction::SubmitAddAccount => {
            // Real add: persist session entry (OAuth token wiring handled by host via online_bridge).
            let username = state.modal_draft.username.trim().to_owned();
            if username.is_empty() { return; }
            let player = if state.modal_draft.player_alias.trim().is_empty() { username.clone() } else { state.modal_draft.player_alias.trim().to_owned() };
            let mut sessions = settings.get("sessions").unwrap_or(serde_json::Value::Array(vec![]));
            match state.modal_draft.platform {
                AccountPlatform::Lichess => {
                    let lichess = crate::gpui_app::online_bridge::lichess_session_value(&username, None, None);
                    crate::gpui_app::online_bridge::upsert_session(&mut sessions, &player, Some(lichess), None);
                }
                AccountPlatform::ChessCom => {
                    let cc = crate::gpui_app::online_bridge::chesscom_session_value(&username);
                    crate::gpui_app::online_bridge::upsert_session(&mut sessions, &player, None, Some(cc));
                }
            }
            settings.set("sessions".to_owned(), sessions);
            state.accounts = load_account_cards(settings);
            state.modal = AccountsModalKind::None;
        }
        AccountsAction::SubmitDownloadGames => {
            // Validate and mark downloading; actual HTTP/download/import is performed by host using online_bridge URL.
            if !is_download_draft_valid(&state.download_draft) {
                return;
            }
            state.download_draft.is_downloading = true;
            state.download_draft.progress = Some(0.0);
            // Keep modal open to show progress; host will update.
        }
        AccountsAction::RefreshAccount(idx) => {
            // Refresh is performed by host (network). We mark last_update placeholder.
            if let Some(acc) = state.accounts.get_mut(idx) {
                acc.last_update = "refresh requested".to_owned();
            }
        }
        AccountsAction::OpenFideInfo => {
            // Host opens URL; we expose the URL here for wiring.
            state.modal = AccountsModalKind::None;
        }
    }
}

fn toggle_vec_item(vec: &mut Vec<String>, item: String) {
    if let Some(pos) = vec.iter().position(|v| v == &item) { vec.remove(pos); } else { vec.push(item); }
}

pub fn fide_info_url() -> &'static str { "https://ratings.fide.com/" }

pub fn build_download_url_for_selected(state: &AccountsUiState) -> Option<String> {
    let acc = state.selected_account()?;
    if acc.platform != AccountPlatform::Lichess { return None; }
    crate::gpui_app::online_bridge::lichess_download_url_for_draft(&acc.username, &state.download_draft).ok()
}

pub fn set_modal_username(state: &mut AccountsUiState, username: String) { state.modal_draft.username = username; }
pub fn set_modal_player_alias(state: &mut AccountsUiState, alias: String) { state.modal_draft.player_alias = alias; }
pub fn set_download_from_date(state: &mut AccountsUiState, date: String) { state.download_draft.from_date = date; }
pub fn set_download_to_date(state: &mut AccountsUiState, date: String) { state.download_draft.to_date = date; }


// ---------------------------------------------------------------------------
// Local interactive building blocks
// ---------------------------------------------------------------------------

fn soft_count_pill(
    text: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .text_role(TextRole::Caption, scale)
        .text_aero(tokens.ink_muted)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

fn calm_empty_panel(
    title_key: &'static str,
    detail_key: &'static str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .w_full()
        .flex_1()
        .min_h_0()
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(empty_state(title_key, detail_key, tokens, metrics, scale))
}

fn modal_header(
    title: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .pb(px(metrics.spacing.sm))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(section_title(title, tokens, scale))
}

fn modal_footer(tokens: &ThemeTokens, metrics: &LayoutMetrics) -> Div {
    gpui_ui::h_flex()
        .w_full()
        .justify_end()
        .gap(px(metrics.spacing.sm))
        .pt(px(metrics.spacing.sm))
        .border_t_1()
        .border_color(rgba(tokens.border_subtle))
}

fn action_button(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    primary: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> gpui::Stateful<Div> {
    let bg = if primary {
        tokens.accent
    } else {
        tokens.surface_subtle
    };
    let fg = if primary {
        tokens.on_accent
    } else {
        tokens.ink
    };
    let border = if primary {
        tokens.accent
    } else {
        tokens.border_subtle
    };
    let hover = rgba(if primary {
        tokens.accent_hover
    } else {
        tokens.hover
    });
    div()
        .id(id.into())
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.md))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Compact, scale)
        .text_aero(fg)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
        .on_click(move |_, _, _| on_click())
        .child(text.into())
}

fn chip_button(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    active: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> gpui::Stateful<Div> {
    let border = if active {
        tokens.accent_border
    } else {
        tokens.border_subtle
    };
    let bg = if active {
        tokens.accent_soft
    } else {
        tokens.surface_subtle
    };
    let fg = if active {
        tokens.accent_ink
    } else {
        tokens.ink_muted
    };
    let hover = rgba(tokens.hover);
    div()
        .id(id.into())
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.md))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Caption, scale)
        .text_aero(fg)
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
        .on_click(move |_, _, _| on_click())
        .child(text.into())
}

fn progress_bar(ratio: f32, tokens: &ThemeTokens, color: Color) -> Div {
    let pct = ratio.clamp(0.0, 1.0) * 100.0;
    div()
        .w_full()
        .h(px(6.0))
        .rounded(px(tokens.radii.sm))
        .bg_aero(tokens.surface_subtle)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(pct / 100.0))
                .bg_aero(color),
        )
}

fn wdl_bar(won: u32, draw: u32, lost: u32, tokens: &ThemeTokens) -> Div {
    let total = (won + draw + lost).max(1) as f32;
    let w_frac = won as f32 / total;
    let d_frac = draw as f32 / total;
    let l_frac = lost as f32 / total;
    let mut bar = gpui_ui::h_flex()
        .w_full()
        .h(px(8.0))
        .rounded(px(tokens.radii.sm))
        .bg_aero(tokens.surface_subtle)
        .overflow_hidden();
    if won > 0 {
        bar = bar.child(div().h_full().w(gpui::relative(w_frac)).bg_aero(tokens.success));
    }
    if draw > 0 {
        bar = bar.child(
            div()
                .h_full()
                .w(gpui::relative(d_frac))
                .bg_aero(tokens.ink_muted),
        );
    }
    if lost > 0 {
        bar = bar.child(div().h_full().w(gpui::relative(l_frac)).bg_aero(tokens.danger));
    }
    bar
}

fn summary_tile(
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    value_color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .px(px(metrics.spacing.md))
        .py(px(metrics.spacing.sm))
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .child(muted(title, tokens, scale))
        .child(
            label(value, TextRole::Label, scale, value_color)
                .font_weight(FontWeight::SEMIBOLD)
                .truncate(),
        )
}

fn labeled_input(
    field_label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    placeholder: impl Into<SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let value: SharedString = value.into();
    let is_empty = value.is_empty();
    gpui_ui::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .child(muted(field_label, tokens, scale))
        .child(
            gpui_ui::adaptive_input_frame(tokens, metrics)
                .w_full()
                .min_w_0()
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border_subtle)
                .child(if is_empty {
                    muted(placeholder, tokens, scale)
                } else {
                    label(value, TextRole::Body, scale, tokens.ink).truncate()
                }),
        )
}

// ---------------------------------------------------------------------------
// Public v0.3.3 accounts list + account cards
// ---------------------------------------------------------------------------

pub fn render_accounts_list_v3(
    state: &AccountsUiState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: AccountsActionCallback,
) -> Div {
    let add_cb = on_action.clone();
    let header = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(px(metrics.spacing.sm))
        .pb(px(metrics.spacing.xs))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(
            gpui_ui::h_flex()
                .items_center()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Workbench.Accounts"), tokens, scale))
                .child(soft_count_pill(
                    state.accounts.len().to_string(),
                    tokens,
                    metrics,
                    scale,
                )),
        )
        .child(action_button(
            "accounts-add-btn",
            t("Home.Accounts.Add"),
            true,
            tokens,
            metrics,
            scale,
            move || add_cb(AccountsAction::OpenAddAccount),
        ));

    let panel = card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(header);

    if state.accounts.is_empty() {
        let empty_add_cb = on_action;
        return panel.child(
            gpui_ui::v_flex()
                .w_full()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap(px(metrics.spacing.sm))
                .p(px(metrics.spacing.lg))
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface_subtle)
                .child(section_title(
                    t("Home.Accounts.Empty.Title"),
                    tokens,
                    scale,
                ))
                .child(muted(
                    t("Home.Accounts.Empty.Description"),
                    tokens,
                    scale,
                ))
                .child(action_button(
                    "accounts-empty-add-btn",
                    t("Home.Accounts.Add"),
                    true,
                    tokens,
                    metrics,
                    scale,
                    move || empty_add_cb(AccountsAction::OpenAddAccount),
                )),
        );
    }

    let mut list = gpui_ui::v_flex()
        .id("accounts-list-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .overflow_y_scroll();

    for (idx, account) in state.accounts.iter().enumerate() {
        let selected = idx == state.selected_index;
        let select_cb = on_action.clone();
        let refresh_cb = on_action.clone();
        let download_cb = on_action.clone();
        let remove_cb = on_action.clone();

        let platform_color = match account.platform {
            AccountPlatform::Lichess => tokens.accent,
            AccountPlatform::ChessCom => tokens.success,
        };
        let auth_badge = if account.has_token {
            badge(
                t("Home.Accounts.Authenticated"),
                tokens.success,
                tokens,
                metrics,
                scale,
            )
        } else {
            soft_count_pill(
                t("Home.Accounts.Casual"),
                tokens,
                metrics,
                scale,
            )
        };

        let hover = rgba(tokens.hover);
        let mut card_item = gpui_ui::v_flex()
            .id(SharedString::from(format!("account-card-{idx}")))
            .w_full()
            .gap(px(metrics.spacing.xs))
            .p(px(metrics.spacing.md))
            .rounded(px(tokens.radii.md))
            .border_aero(if selected {
                tokens.accent_border
            } else {
                tokens.border_subtle
            })
            .bg_aero(if selected {
                tokens.accent_soft
            } else {
                tokens.surface
            })
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(move |_, _, _| select_cb(AccountsAction::SelectAccount(idx)))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .items_center()
                    .gap(px(metrics.spacing.xs))
                    .child(badge(
                        account.platform.short_label(),
                        platform_color,
                        tokens,
                        metrics,
                        scale,
                    ))
                    .child(
                        label(
                            account.username.clone(),
                            TextRole::Label,
                            scale,
                            tokens.ink,
                        )
                        .font_weight(FontWeight::SEMIBOLD)
                        .min_w_0()
                        .truncate(),
                    )
                    .child(auth_badge),
            )
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap(px(metrics.spacing.xs))
                    .child(chip_button(
                        format!("acc-refresh-{idx}"),
                        t("Home.Accounts.UpdateStats"),
                        false,
                        tokens,
                        metrics,
                        scale,
                        move || refresh_cb(AccountsAction::RefreshAccount(idx)),
                    ))
                    .child(chip_button(
                        format!("acc-download-{idx}"),
                        t("Home.Accounts.DownloadGames"),
                        false,
                        tokens,
                        metrics,
                        scale,
                        move || download_cb(AccountsAction::OpenDownloadGames(idx)),
                    ))
                    .child(chip_button(
                        format!("acc-remove-{idx}"),
                        t("Common.Remove"),
                        false,
                        tokens,
                        metrics,
                        scale,
                        move || remove_cb(AccountsAction::OpenConfirmRemove(idx)),
                    )),
            );

        for stat in account.stats.iter().take(4) {
            let (diff_text, diff_color) = if stat.diff > 0 {
                (format!("↑{}", stat.diff), tokens.success)
            } else if stat.diff < 0 {
                (format!("↓{}", stat.diff.abs()), tokens.danger)
            } else {
                ("→0".to_owned(), tokens.ink_muted)
            };
            card_item = card_item.child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(metrics.spacing.sm))
                    .child(muted(stat.label.clone(), tokens, scale))
                    .child(
                        gpui_ui::h_flex()
                            .items_center()
                            .gap(px(metrics.spacing.xs))
                            .child(badge(diff_text, diff_color, tokens, metrics, scale))
                            .child(
                                label(
                                    stat.value.to_string(),
                                    TextRole::Compact,
                                    scale,
                                    tokens.ink,
                                )
                                .font_weight(FontWeight::SEMIBOLD),
                            ),
                    ),
            );
        }

        let ratio = account.download_progress.unwrap_or_else(|| {
            if account.total_games > 0 {
                account.downloaded_games as f32 / account.total_games as f32
            } else {
                0.0
            }
        });
        let last_update = t("Home.Accounts.LastUpdate").replace("{{date}}", &account.last_update);
        card_item = card_item
            .child(progress_bar(ratio, tokens, platform_color))
            .child(
                gpui_ui::h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(muted(
                        format!(
                            "{} / {} {}",
                            account.downloaded_games,
                            account.total_games,
                            t("Common.Games")
                        ),
                        tokens,
                        scale,
                    ))
                    .child(muted(last_update, tokens, scale)),
            );

        list = list.child(card_item);
    }

    panel.child(list)
}

// ---------------------------------------------------------------------------
// Public v0.3.3 Personal Card (Overview / Ratings / Openings)
// ---------------------------------------------------------------------------

pub fn render_personal_card_v3(
    state: &AccountsUiState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: AccountsActionCallback,
) -> Div {
    let Some(account) = state.selected_account() else {
        return card(tokens, metrics)
            .size_full()
            .min_w_0()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap(px(metrics.spacing.sm))
            .child(section_title(t("Home.Accounts.EmptyTitle"), tokens, scale))
            .child(muted(t("Home.Accounts.EmptyDesc"), tokens, scale));
    };

    let fide_cb = on_action.clone();
    let header = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(px(metrics.spacing.sm))
        .pb(px(metrics.spacing.xs))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(
            gpui_ui::h_flex()
                .min_w_0()
                .items_center()
                .gap(px(metrics.spacing.xs))
                .child(section_title(account.player.clone(), tokens, scale))
                .child(badge(
                    account.platform.short_label(),
                    tokens.accent,
                    tokens,
                    metrics,
                    scale,
                )),
        )
        .child(chip_button(
            "personal-fide-info-btn",
            t("Databases.FIDE.Info"),
            false,
            tokens,
            metrics,
            scale,
            move || fide_cb(AccountsAction::OpenFideInfo),
        ));

    let tabs_bar = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.xs))
        .child({
            let cb = on_action.clone();
            chip_button(
                "personal-tab-overview",
                t("Home.Personal.Overview"),
                state.active_tab == PersonalCardTab::Overview,
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SwitchPersonalTab(PersonalCardTab::Overview)),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "personal-tab-ratings",
                t("Home.Personal.Ratings"),
                state.active_tab == PersonalCardTab::Ratings,
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SwitchPersonalTab(PersonalCardTab::Ratings)),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "personal-tab-openings",
                t("Home.Personal.Openings"),
                state.active_tab == PersonalCardTab::Openings,
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SwitchPersonalTab(PersonalCardTab::Openings)),
            )
        });

    let body = match state.active_tab {
        PersonalCardTab::Overview => {
            render_overview_panel(state, tokens, metrics, scale, on_action)
        }
        PersonalCardTab::Ratings => render_ratings_panel(state, tokens, metrics, scale, on_action),
        PersonalCardTab::Openings => {
            render_openings_panel(state, tokens, metrics, scale, on_action)
        }
    };

    card(tokens, metrics)
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.sm))
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(header)
        .child(tabs_bar)
        .child(body)
}

fn render_overview_panel(
    state: &AccountsUiState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: AccountsActionCallback,
) -> Div {
    let total_won: u32 = state.activity.iter().map(|b| b.won).sum();
    let total_draw: u32 = state.activity.iter().map(|b| b.draw).sum();
    let total_lost: u32 = state.activity.iter().map(|b| b.lost).sum();
    let total_games = total_won + total_draw + total_lost;
    let max_bucket = state
        .activity
        .iter()
        .map(|b| b.won + b.draw + b.lost)
        .max()
        .unwrap_or(1)
        .max(1);

    let filters = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-site-all",
                t("Home.Personal.AllWebsites"),
                state.website_filter.is_none(),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetWebsiteFilter(None)),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-site-lichess",
                t("Insights.LichessAccount"),
                state.website_filter == Some(AccountPlatform::Lichess),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetWebsiteFilter(Some(AccountPlatform::Lichess))),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-site-chesscom",
                t("Insights.ChessComAccount"),
                state.website_filter == Some(AccountPlatform::ChessCom),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetWebsiteFilter(Some(AccountPlatform::ChessCom))),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-color-all",
                t("Home.Personal.AllColors"),
                state.color_filter == "all",
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetColorFilter("all".to_owned())),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-color-white",
                t("Home.Personal.AsWhite"),
                state.color_filter == "white",
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetColorFilter("white".to_owned())),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-color-black",
                t("Home.Personal.AsBlack"),
                state.color_filter == "black",
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetColorFilter("black".to_owned())),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-granularity",
                if state.activity_monthly {
                    t("Home.Personal.GamesPerMonth")
                } else {
                    t("Home.Personal.GamesPerYear")
                },
                true,
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::ToggleActivityGranularity),
            )
        });

    let tc_filters = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs))
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-tc-all",
                t("Common.All"),
                state.time_control_filter.is_none(),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetTimeControlFilter(None)),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-tc-bullet",
                t("TimeControl.Bullet"),
                state.time_control_filter.as_deref() == Some("bullet"),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetTimeControlFilter(Some("bullet".to_owned()))),
            )
        })
        .child({
            let cb = on_action.clone();
            chip_button(
                "ov-tc-blitz",
                t("TimeControl.Blitz"),
                state.time_control_filter.as_deref() == Some("blitz"),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetTimeControlFilter(Some("blitz".to_owned()))),
            )
        })
        .child({
            let cb = on_action;
            chip_button(
                "ov-tc-rapid",
                t("TimeControl.Rapid"),
                state.time_control_filter.as_deref() == Some("rapid"),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::SetTimeControlFilter(Some("rapid".to_owned()))),
            )
        });

    let mut panel = gpui_ui::v_flex()
        .id("personal-overview-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .overflow_y_scroll()
        .child(filters)
        .child(tc_filters)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(summary_tile(
                    t("Common.Games"),
                    total_games.to_string(),
                    tokens.ink,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(summary_tile(
                    t("Home.Personal.Wins"),
                    total_won.to_string(),
                    tokens.success,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(summary_tile(
                    t("Home.Personal.Draws"),
                    total_draw.to_string(),
                    tokens.ink_muted,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(summary_tile(
                    t("Home.Personal.Losses"),
                    total_lost.to_string(),
                    tokens.danger,
                    tokens,
                    metrics,
                    scale,
                )),
        )
        .child(wdl_bar(total_won, total_draw, total_lost, tokens))
        .child(section_title(t("Home.Personal.Activity"), tokens, scale));

    if state.activity.is_empty() {
        return div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(panel.child(muted(t("Home.Personal.NoGames"), tokens, scale)));
    }

    let mut bars = gpui_ui::h_flex()
        .w_full()
        .h(px(120.0))
        .items_end()
        .gap(px(metrics.spacing.xs))
        .p(px(metrics.spacing.sm))
        .rounded(px(tokens.radii.sm))
        .bg_aero(tokens.surface_subtle)
        .overflow_hidden();

    for bucket in state.activity.iter().take(12) {
        let count = bucket.won + bucket.draw + bucket.lost;
        let height_px = ((count as f32 / max_bucket as f32) * 80.0).max(4.0);
        bars = bars.child(
            gpui_ui::v_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_end()
                .gap(px(metrics.spacing.xxs))
                .child(
                    div()
                        .w_full()
                        .h(px(height_px))
                        .rounded(px(tokens.radii.sm))
                        .bg_aero(tokens.accent),
                )
                .child(muted(bucket.label.clone(), tokens, scale)),
        );
    }

    panel = panel.child(bars);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(panel)
}

fn render_ratings_panel(
    state: &AccountsUiState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: AccountsActionCallback,
) -> Div {
    let first = state.rating_points.first().map(|p| p.rating);
    let last = state.rating_points.last().map(|p| p.rating);
    let peak = state.rating_points.iter().map(|p| p.rating).max();
    let change = match (first, last) {
        (Some(f), Some(l)) => l as i64 - f as i64,
        _ => 0,
    };

    let mut range_tabs = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs));
    for (idx, range) in RatingDateRange::ALL.into_iter().enumerate() {
        let cb = on_action.clone();
        range_tabs = range_tabs.child(chip_button(
            format!("rating-range-{idx}"),
            range.short_label(),
            state.date_range == range,
            tokens,
            metrics,
            scale,
            move || cb(AccountsAction::SetDateRange(range)),
        ));
    }

    let change_color = if change > 0 {
        tokens.success
    } else if change < 0 {
        tokens.danger
    } else {
        tokens.ink_muted
    };
    let change_text = if change > 0 {
        format!("+{change}")
    } else {
        change.to_string()
    };

    let summary_row = gpui_ui::h_flex()
        .w_full()
        .gap(px(metrics.spacing.sm))
        .child(summary_tile(
            t("Home.Personal.Latest"),
            last.map(|v| v.to_string()).unwrap_or_else(|| "—".to_owned()),
            tokens.ink,
            tokens,
            metrics,
            scale,
        ))
        .child(summary_tile(
            t("Home.Personal.Highest"),
            peak.map(|v| v.to_string()).unwrap_or_else(|| "—".to_owned()),
            tokens.accent,
            tokens,
            metrics,
            scale,
        ))
        .child(summary_tile(
            t("Home.Personal.Change"),
            if last.is_some() {
                change_text
            } else {
                "—".to_owned()
            },
            change_color,
            tokens,
            metrics,
            scale,
        ));

    let values: Vec<u32> = state.rating_points.iter().map(|p| p.rating).collect();
    let line_color = gpui::Hsla::from(rgba(tokens.accent));
    let fill_color = gpui::Hsla::from(gpui::rgba(Color::rgba(31, 127, 212, 0.16).to_rgba_u32()));
    let grid_color = gpui::Hsla::from(rgba(tokens.border));

    let chart = gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width).max(1.0);
            let h = f32::from(bounds.size.height).max(1.0);
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);

            for step in 0..=2 {
                let y = y0 + (step as f32 / 2.0) * h;
                let mut grid = gpui::PathBuilder::stroke(px(1.0));
                grid.move_to(gpui::point(px(x0), px(y)));
                grid.line_to(gpui::point(px(x0 + w), px(y)));
                if let Ok(path) = grid.build() {
                    window.paint_path(path, grid_color);
                }
            }

            if values.len() < 2 {
                return;
            }
            let min_v = *values.iter().min().unwrap_or(&0) as f32;
            let max_v = *values.iter().max().unwrap_or(&1) as f32;
            let span = (max_v - min_v).max(10.0);
            let count = values.len();

            let point_for = |idx: usize, val: u32| {
                let x = x0 + (idx as f32 / (count - 1) as f32) * w;
                let norm = (val as f32 - min_v) / span;
                let y = y0 + h - norm * (h * 0.86) - h * 0.07;
                gpui::point(px(x), px(y))
            };

            let mut area = gpui::PathBuilder::fill();
            area.move_to(gpui::point(px(x0), px(y0 + h)));
            for (i, &val) in values.iter().enumerate() {
                area.line_to(point_for(i, val));
            }
            area.line_to(gpui::point(px(x0 + w), px(y0 + h)));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(path, fill_color);
            }

            let mut stroke = gpui::PathBuilder::stroke(px(2.0));
            for (i, &val) in values.iter().enumerate() {
                let pt = point_for(i, val);
                if i == 0 {
                    stroke.move_to(pt);
                } else {
                    stroke.line_to(pt);
                }
            }
            if let Ok(path) = stroke.build() {
                window.paint_path(path, line_color);
            }
        },
    )
    .size_full();

    gpui_ui::v_flex()
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .child(range_tabs)
        .child(section_title(t("Home.Personal.RatingHistory"), tokens, scale))
        .child(summary_row)
        .child(if state.rating_points.is_empty() {
            div()
                .flex_1()
                .w_full()
                .rounded(px(tokens.radii.sm))
                .bg_aero(tokens.surface_subtle)
                .flex()
                .items_center()
                .justify_center()
                .child(muted(t("Home.Personal.NoRatings"), tokens, scale))
        } else {
            div()
                .w_full()
                .h(px(160.0))
                .p(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .bg_aero(tokens.surface_subtle)
                .child(chart)
        })
}

fn render_openings_panel(
    state: &AccountsUiState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: AccountsActionCallback,
) -> Div {
    let color_toggle = gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(
            gpui_ui::h_flex()
                .gap(px(metrics.spacing.xs))
                .child({
                    let cb = on_action.clone();
                    chip_button(
                        "openings-white",
                        t("Fen.White"),
                        state.opening_is_white,
                        tokens,
                        metrics,
                        scale,
                        move || cb(AccountsAction::OpeningSetColor(true)),
                    )
                })
                .child({
                    let cb = on_action.clone();
                    chip_button(
                        "openings-black",
                        t("Fen.Black"),
                        !state.opening_is_white,
                        tokens,
                        metrics,
                        scale,
                        move || cb(AccountsAction::OpeningSetColor(false)),
                    )
                }),
        )
        .child({
            let cb = on_action.clone();
            let depth = state.opening_history.len();
            chip_button(
                "openings-back",
                t("OpeningsPanel.Back"),
                false,
                tokens,
                metrics,
                scale,
                move || {
                    let target = if depth > 1 { Some(depth - 2) } else { None };
                    cb(AccountsAction::OpeningJumpTo(target));
                },
            )
        });

    let mut crumbs = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child({
            let cb = on_action.clone();
            chip_button(
                "openings-crumb-start",
                t("OpeningsPanel.Start"),
                state.opening_history.is_empty(),
                tokens,
                metrics,
                scale,
                move || cb(AccountsAction::OpeningJumpTo(None)),
            )
        });

    for (idx, san) in state.opening_history.iter().enumerate() {
        let cb = on_action.clone();
        crumbs = crumbs.child(muted("/", tokens, scale)).child(chip_button(
            format!("openings-crumb-{idx}"),
            san.clone(),
            idx + 1 == state.opening_history.len(),
            tokens,
            metrics,
            scale,
            move || cb(AccountsAction::OpeningJumpTo(Some(idx))),
        ));
    }

    let mut panel = gpui_ui::v_flex()
        .id("personal-openings-scroll")
        .w_full()
        .flex_1()
        .min_h_0()
        .gap(px(metrics.spacing.sm))
        .overflow_y_scroll()
        .child(color_toggle)
        .child(crumbs);

    if state.opening_rows.is_empty() {
        return div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(panel.child(muted(t("OpeningsPanel.NoDatabase"), tokens, scale)));
    }

    let total_games: u32 = state.opening_rows.iter().map(|r| r.total).sum::<u32>().max(1);
    for (idx, row_item) in state.opening_rows.iter().enumerate() {
        let cb = on_action.clone();
        let san = row_item.san.clone();
        let share_pct = ((row_item.total as f32 / total_games as f32) * 100.0).round() as u32;
        let denom = row_item.total.max(1) as f32;
        let win_pct = ((row_item.won as f32 / denom) * 100.0).round() as u32;
        let draw_pct = ((row_item.draw as f32 / denom) * 100.0).round() as u32;
        let loss_pct = 100u32.saturating_sub(win_pct + draw_pct);

        let hover = rgba(tokens.hover);
        panel = panel.child(
            gpui_ui::v_flex()
                .id(SharedString::from(format!("opening-row-{idx}")))
                .w_full()
                .gap(px(metrics.spacing.xxs))
                .px(px(metrics.spacing.md))
                .py(px(metrics.spacing.sm))
                .rounded(px(tokens.radii.md))
                .border_aero(tokens.border_subtle)
                .bg_aero(tokens.surface_subtle)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(move |_, _, _| cb(AccountsAction::OpeningDrillIn(san.clone())))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            gpui_ui::h_flex()
                                .min_w_0()
                                .gap(px(metrics.spacing.xs))
                                .child(
                                    label(
                                        row_item.san.clone(),
                                        TextRole::Compact,
                                        scale,
                                        tokens.ink,
                                    )
                                    .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(muted(
                                    row_item.opening_name.clone().unwrap_or_default(),
                                    tokens,
                                    scale,
                                )),
                        )
                        .child(muted(
                            format!("{} · {share_pct}%", row_item.total),
                            tokens,
                            scale,
                        )),
                )
                .child(wdl_bar(row_item.won, row_item.draw, row_item.lost, tokens))
                .child(muted(
                    format!("{win_pct}% / {draw_pct}% / {loss_pct}%"),
                    tokens,
                    scale,
                )),
        );
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(panel)
}

// ---------------------------------------------------------------------------
// Public v0.3.3 Account / Download Games modals
// ---------------------------------------------------------------------------

pub fn render_account_modal(
    state: &AccountsUiState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: AccountsActionCallback,
) -> Div {
    let draft = &state.modal_draft;
    let cancel_cb = on_action.clone();
    let submit_cb = on_action.clone();
    let lichess_cb = on_action.clone();
    let chesscom_cb = on_action.clone();
    let oauth_cb = on_action;

    let content = div()
        .id("account-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(gpui_ui::v_flex().w_full().gap(px(metrics.spacing.md))
        .child(labeled_input(
            t("Home.Accounts.PlayerName"),
            draft.player_alias.clone(),
            t("Home.Accounts.PlayerName.Desc"),
            tokens,
            metrics,
            scale,
        ))
        .child(
            gpui_ui::v_flex()
                .gap(px(metrics.spacing.xs))
                .child(muted(t("Home.Accounts.Website"), tokens, scale))
                .child(
                    gpui_ui::h_flex()
                        .gap(px(metrics.spacing.xs))
                        .child(chip_button(
                            "modal-site-lichess",
                            t("Insights.LichessAccount"),
                            draft.platform == AccountPlatform::Lichess,
                            tokens,
                            metrics,
                            scale,
                            move || lichess_cb(AccountsAction::SetModalPlatform(AccountPlatform::Lichess)),
                        ))
                        .child(chip_button(
                            "modal-site-chesscom",
                            t("Insights.ChessComAccount"),
                            draft.platform == AccountPlatform::ChessCom,
                            tokens,
                            metrics,
                            scale,
                            move || {
                                chesscom_cb(AccountsAction::SetModalPlatform(
                                    AccountPlatform::ChessCom,
                                ))
                            },
                        )),
                ),
        )
        .child(labeled_input(
            t("Home.Accounts.Username"),
            draft.username.clone(),
            t("Home.Accounts.EnterUsername"),
            tokens,
            metrics,
            scale,
        ))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(metrics.spacing.sm))
                .child(
                    gpui_ui::v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(metrics.spacing.xxs))
                        .child(label(
                            t("Home.Accounts.LoginWithBrowser"),
                            TextRole::Compact,
                            scale,
                            tokens.ink,
                        ))
                        .child(muted(
                            t("Home.Accounts.LoginWithBrowser.Desc"),
                            tokens,
                            scale,
                        )),
                )
                .child(chip_button(
                    "modal-oauth-toggle",
                    if draft.use_oauth {
                        t("Common.On")
                    } else {
                        t("Common.Off")
                    },
                    draft.use_oauth,
                    tokens,
                    metrics,
                    scale,
                    move || oauth_cb(AccountsAction::ToggleModalOAuth),
                )),
        ));

    card(tokens, metrics)
        .w(px(460.0))
        .max_w_full()
        .max_h(px(680.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(t("Home.Accounts.Add"), tokens, metrics, scale))
        .child(content)
        .child(
            modal_footer(tokens, metrics)
                .child(action_button(
                    "modal-account-cancel",
                    t("Common.Cancel"),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || cancel_cb(AccountsAction::CloseModal),
                ))
                .child(action_button(
                    "modal-account-submit",
                    t("Home.Accounts.Add"),
                    true,
                    tokens,
                    metrics,
                    scale,
                    move || submit_cb(AccountsAction::SubmitAddAccount),
                )),
        )
}

pub fn render_download_games_modal(
    state: &AccountsUiState,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_action: AccountsActionCallback,
) -> Div {
    let draft = &state.download_draft;
    let mut variant_chips = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs));
    for variant in chess_core::Variant::ALL {
        let key = variant.key();
        let cb = on_action.clone();
        let active = draft.variants.iter().any(|v| v == key);
        let owned = key.to_owned();
        variant_chips = variant_chips.child(chip_button(
            format!("dl-variant-{key}"),
            variant.label(),
            active,
            tokens,
            metrics,
            scale,
            move || cb(AccountsAction::ToggleDownloadVariant(owned.clone())),
        ));
    }

    let mut speed_chips = gpui_ui::h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(metrics.spacing.xs));
    for speed in DOWNLOAD_SPEEDS {
        let key = speed.as_str();
        let lbl = t(speed.label_key());
        let cb = on_action.clone();
        let active = draft.speeds.iter().any(|s| s == key);
        let owned = key.to_owned();
        speed_chips = speed_chips.child(chip_button(
            format!("dl-speed-{key}"),
            lbl,
            active,
            tokens,
            metrics,
            scale,
            move || cb(AccountsAction::ToggleDownloadSpeed(owned.clone())),
        ));
    }

    let rated_cb = on_action.clone();
    let casual_cb = on_action.clone();
    let cancel_cb = on_action.clone();
    let submit_cb = on_action;

    let mut content = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.md))
        .child(muted(t("Board.Variant"), tokens, scale))
        .child(variant_chips)
        .child(muted(t("Board.Database.TimeControl"), tokens, scale))
        .child(speed_chips)
        .child(muted(t("Home.Accounts.TimeControlHint"), tokens, scale))
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.xs))
                .child(chip_button(
                    "dl-rated-toggle",
                    t("Home.Accounts.Rated"),
                    draft.rated,
                    tokens,
                    metrics,
                    scale,
                    move || rated_cb(AccountsAction::ToggleDownloadRated),
                ))
                .child(chip_button(
                    "dl-casual-toggle",
                    t("Home.Accounts.Casual"),
                    draft.casual,
                    tokens,
                    metrics,
                    scale,
                    move || casual_cb(AccountsAction::ToggleDownloadCasual),
                )),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .gap(px(metrics.spacing.sm))
                .child(div().flex_1().min_w_0().child(labeled_input(
                    t("Common.From"),
                    draft.from_date.clone(),
                    t("Common.PickDate"),
                    tokens,
                    metrics,
                    scale,
                )))
                .child(div().flex_1().min_w_0().child(labeled_input(
                    t("Common.To"),
                    draft.to_date.clone(),
                    t("Common.PickDate"),
                    tokens,
                    metrics,
                    scale,
                ))),
        );

    if let Some(progress) = draft.progress {
        content = content.child(progress_bar(progress, tokens, tokens.accent)).child(muted(
            format!("{} {}%", t("Common.Downloading"), (progress.clamp(0.0, 1.0) * 100.0).round()),
            tokens,
            scale,
        ));
    }

    let body = div()
        .id("download-games-modal-body")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(content);

    card(tokens, metrics)
        .w(px(500.0))
        .max_w_full()
        .max_h(px(720.0))
        .overflow_hidden()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .gap(px(metrics.spacing.md))
        .child(modal_header(
            t("Home.Accounts.DownloadGames"),
            tokens,
            metrics,
            scale,
        ))
        .child(body)
        .child(
            modal_footer(tokens, metrics)
                .child(action_button(
                    "dl-cancel-btn",
                    t("Common.Cancel"),
                    false,
                    tokens,
                    metrics,
                    scale,
                    move || cancel_cb(AccountsAction::CloseModal),
                ))
                .child(action_button(
                    "dl-submit-btn",
                    t("Common.Download"),
                    true,
                    tokens,
                    metrics,
                    scale,
                    move || submit_cb(AccountsAction::SubmitDownloadGames),
                )),
        )
}
