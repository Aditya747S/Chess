//! Accounts screen reading `sessions` from `platform::settings::LegacySettings`.
//! Sensitive fields (`lichess.accessToken`) are never logged or rendered.

use gpui::Div;
use platform::settings::LegacySettings;
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::FontScale;

use super::{badge, card, empty_state, mono_row, muted, row, section_title, t};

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
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Workbench.Accounts"), tokens, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Workbench.UserAccounts"),
            accounts.len().to_string(),
            scale,
        ));

    if accounts.is_empty() {
        return panel.child(empty_state(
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
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .child(empty_state(
                "Workbench.UserAccounts",
                "Workbench.Accounts",
                tokens,
                metrics,
                scale,
            ));
    };

    let mut detail = card(tokens, metrics)
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(
            first
                .player
                .clone()
                .unwrap_or_else(|| t("Workbench.UserAccounts")),
            tokens,
            scale,
        ));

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
            badge(
                t("Home.Accounts.Casual"),
                tokens.ink_muted,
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
