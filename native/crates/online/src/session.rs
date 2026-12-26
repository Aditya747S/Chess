//! Account session persistence model matching v0.3.3
//! `src/utils/session.ts` and the `sessions` localStorage key operations in
//! `src/components/home/Accounts.tsx` / `AccountCards.tsx`.
//!
//! Tokens are stored in the same `accessToken` field/serialization as before
//! but never appear in `Debug`/logs. Persistence stays in the app/platform
//! boundary; this module is pure session model + merge helpers.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::chesscom::ChessComStats;
use crate::lichess::LichessAccount;
use crate::secret::SecretString;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LichessSession {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_token: Option<SecretString>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub account: LichessAccount,
}

impl fmt::Debug for LichessSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LichessSession")
            .field(
                "access_token",
                &self.access_token.as_ref().map(|_| "<redacted>"),
            )
            .field("username", &self.username)
            .field("account", &self.account)
            .finish()
    }
}

impl LichessSession {
    /// True when an OAuth access token is attached (`Boolean(token)`).
    pub fn has_token(&self) -> bool {
        self.access_token
            .as_ref()
            .is_some_and(|token| !token.is_empty())
    }

    pub fn token(&self) -> Option<&SecretString> {
        self.access_token.as_ref().filter(|token| !token.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChessComSession {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub stats: ChessComStats,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lichess: Option<LichessSession>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chess_com: Option<ChessComSession>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<String>,
    #[serde(default)]
    pub updated_at: i64,
}

impl Session {
    pub fn display_player(&self) -> String {
        if let Some(player) = self.player.as_deref().filter(|player| !player.is_empty()) {
            return player.to_owned();
        }
        if let Some(lichess) = &self.lichess {
            if !lichess.username.is_empty() {
                return lichess.username.clone();
            }
        }
        if let Some(chesscom) = &self.chess_com {
            if !chesscom.username.is_empty() {
                return chesscom.username.clone();
            }
        }
        String::new()
    }

    pub fn has_lichess_token(&self) -> bool {
        self.lichess
            .as_ref()
            .is_some_and(LichessSession::has_token)
    }
}

pub const SESSIONS_STORAGE_KEY: &str = "sessions";

/// Adds/replaces a Chess.com session for the same username, appending the new
/// entry at the end (Accounts.tsx `addChessComSession`).
pub fn add_chesscom_session(
    sessions: &mut Vec<Session>,
    alias: &str,
    username: &str,
    stats: ChessComStats,
    updated_at: i64,
) {
    sessions.retain(|session| {
        session
            .chess_com
            .as_ref()
            .is_none_or(|existing| existing.username != username)
    });
    sessions.push(Session {
        lichess: None,
        chess_com: Some(ChessComSession {
            username: username.to_owned(),
            stats,
        }),
        player: Some(alias.to_owned()),
        updated_at,
    });
}

/// Adds/replaces a Lichess session for the same username
/// (Accounts.tsx `addLichessSession`).
pub fn add_lichess_session(
    sessions: &mut Vec<Session>,
    alias: &str,
    username: &str,
    account: LichessAccount,
    access_token: Option<SecretString>,
    updated_at: i64,
) {
    sessions.retain(|session| {
        session
            .lichess
            .as_ref()
            .is_none_or(|existing| existing.username != username)
    });
    sessions.push(Session {
        lichess: Some(LichessSession {
            access_token,
            username: username.to_owned(),
            account,
        }),
        chess_com: None,
        player: Some(alias.to_owned()),
        updated_at,
    });
}

/// Reloads a stored Lichess account in place, preserving token/username/alias
/// (AccountCards.tsx `reload`).
pub fn update_lichess_account(
    sessions: &mut [Session],
    account_id: &str,
    account: LichessAccount,
    updated_at: i64,
) -> bool {
    let mut updated = false;
    for session in sessions.iter_mut() {
        if session
            .lichess
            .as_ref()
            .is_some_and(|lichess| lichess.account.id == account_id)
        {
            if let Some(lichess) = session.lichess.as_mut() {
                lichess.account = account.clone();
                session.updated_at = updated_at;
                updated = true;
            }
        }
    }
    updated
}

pub fn update_chesscom_stats(
    sessions: &mut [Session],
    username: &str,
    stats: ChessComStats,
    updated_at: i64,
) -> bool {
    let mut updated = false;
    for session in sessions.iter_mut() {
        if session
            .chess_com
            .as_ref()
            .is_some_and(|chesscom| chesscom.username == username)
        {
            if let Some(chesscom) = session.chess_com.as_mut() {
                chesscom.stats = stats.clone();
                session.updated_at = updated_at;
                updated = true;
            }
        }
    }
    updated
}

/// Renames the player alias for every session matching `from` by player,
/// Lichess username or Chess.com username (AccountCards.tsx edit action).
pub fn rename_player(sessions: &mut [Session], from: &str, to: &str) {
    for session in sessions.iter_mut() {
        let matches = session.player.as_deref() == Some(from)
            || session
                .lichess
                .as_ref()
                .is_some_and(|lichess| lichess.username == from)
            || session
                .chess_com
                .as_ref()
                .is_some_and(|chesscom| chesscom.username == from);
        if matches {
            session.player = Some(to.to_owned());
        }
    }
}

/// Removes every session belonging to a player name (AccountCards.tsx X).
pub fn remove_player(sessions: &mut Vec<Session>, name: &str) {
    sessions.retain(|session| {
        session.player.as_deref() != Some(name)
            && session
                .lichess
                .as_ref()
                .is_none_or(|lichess| lichess.username != name)
            && session
                .chess_com
                .as_ref()
                .is_none_or(|chesscom| chesscom.username != name)
    });
}

/// Removes one Lichess account by account id (AccountCard logout).
pub fn remove_lichess_account(sessions: &mut Vec<Session>, account_id: &str) {
    sessions.retain(|session| {
        session
            .lichess
            .as_ref()
            .is_none_or(|lichess| lichess.account.id != account_id)
    });
}

pub fn remove_chesscom_account(sessions: &mut Vec<Session>, username: &str) {
    sessions.retain(|session| {
        session
            .chess_com
            .as_ref()
            .is_none_or(|chesscom| chesscom.username != username)
    });
}

/// Unique player groups in insertion order (AccountCards playerNames).
pub fn player_names(sessions: &[Session]) -> Vec<String> {
    let mut names = Vec::new();
    for session in sessions {
        let name = session.display_player();
        if name.is_empty() {
            continue;
        }
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Groups sessions by player alias/username (AccountCards `playerSessions`).
pub fn group_sessions_by_player(sessions: &[Session]) -> Vec<(String, Vec<Session>)> {
    let mut groups: Vec<(String, Vec<Session>)> = Vec::new();
    for name in player_names(sessions) {
        let matching: Vec<Session> = sessions
            .iter()
            .filter(|session| {
                session.display_player() == name
                    || session.player.as_deref() == Some(name.as_str())
                    || session
                        .lichess
                        .as_ref()
                        .is_some_and(|lichess| lichess.username == name)
                    || session
                        .chess_com
                        .as_ref()
                        .is_some_and(|chesscom| chesscom.username == name)
            })
            .cloned()
            .collect();
        groups.push((name, matching));
    }
    groups
}

pub fn serialize_sessions(sessions: &[Session]) -> Result<String, OnlineError> {
    serde_json::to_string(sessions).map_err(|error| OnlineError::InvalidResponse {
        detail: error.to_string(),
    })
}

pub fn parse_sessions(json: &str) -> Result<Vec<Session>, OnlineError> {
    serde_json::from_str(json).map_err(|error| OnlineError::InvalidResponse {
        detail: error.to_string(),
    })
}

use crate::error::OnlineError;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chesscom::{ChessComPerf, ChessComPerfLast, ChessComPerfRecord};

    fn stats() -> ChessComStats {
        ChessComStats {
            chess_blitz: Some(ChessComPerf {
                last: ChessComPerfLast {
                    rating: 1500,
                    date: 1,
                    rd: None,
                },
                record: ChessComPerfRecord {
                    win: 1,
                    loss: 2,
                    draw: 3,
                },
            }),
            ..Default::default()
        }
    }

    fn lichess_account() -> LichessAccount {
        LichessAccount {
            id: "alice-id".to_owned(),
            username: "alice".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn serializes_exact_v0_3_3_session_shape() {
        let mut sessions = Vec::new();
        add_lichess_session(
            &mut sessions,
            "Me",
            "alice",
            lichess_account(),
            Some(SecretString::new("tok-123")),
            42,
        );
        add_chesscom_session(&mut sessions, "Me", "alice_cc", stats(), 43);
        let json = serialize_sessions(&sessions).unwrap();
        assert!(json.contains("\"accessToken\":\"tok-123\""));
        assert!(json.contains("\"username\":\"alice\""));
        assert!(json.contains("\"updatedAt\":42"));
        assert!(json.contains("\"chessCom\""));
        assert!(!format!("{sessions:?}").contains("tok-123"));
        let parsed = parse_sessions(&json).unwrap();
        assert_eq!(parsed, sessions);
        assert_eq!(player_names(&sessions), vec!["Me".to_owned()]);
        assert_eq!(group_sessions_by_player(&sessions).len(), 1);
        assert!(!json.contains("access_token"));
    }

    #[test]
    fn replaces_same_provider_username_and_updates_in_place() {
        let mut sessions = Vec::new();
        add_lichess_session(&mut sessions, "A", "alice", lichess_account(), None, 1);
        add_lichess_session(&mut sessions, "B", "alice", lichess_account(), None, 2);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].player.as_deref(), Some("B"));
        let mut account = lichess_account();
        account.username = "alice2".to_owned();
        assert!(update_lichess_account(&mut sessions, "alice-id", account, 3));
        assert_eq!(sessions[0].updated_at, 3);
        assert!(sessions[0].lichess.as_ref().unwrap().account.username == "alice2");
        rename_player(&mut sessions, "B", "C");
        assert_eq!(sessions[0].player.as_deref(), Some("C"));
        remove_player(&mut sessions, "C");
        assert!(sessions.is_empty());
    }

    #[test]
    fn removes_sessions_by_account_username() {
        let mut sessions = Vec::new();
        add_chesscom_session(&mut sessions, "A", "bob", stats(), 1);
        add_lichess_session(&mut sessions, "A", "alice", lichess_account(), None, 1);
        remove_chesscom_account(&mut sessions, "bob");
        assert_eq!(sessions.len(), 1);
        remove_lichess_account(&mut sessions, "alice-id");
        assert!(sessions.is_empty());
    }
}
