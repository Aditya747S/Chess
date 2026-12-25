//! Sensitive strings (OAuth tokens/passwords) that never expose their value
//! through `Debug` or `Display`. Serialization matches the v0.3.3 session JSON
//! shape (`"accessToken": "<token>"`).

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Explicit access for adding headers or storing a session. Callers must
    /// not log the returned string.
    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<String> for SecretString {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SecretString {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString(<redacted>)")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_and_display_do_not_leak_the_token() {
        let secret = SecretString::new("super-secret-token");
        assert!(!format!("{secret:?}").contains("super-secret-token"));
        assert!(!format!("{secret}").contains("super-secret-token"));
        assert_eq!(secret.expose_secret(), "super-secret-token");
        assert_eq!(serde_json::to_string(&secret).unwrap(), "\"super-secret-token\"");
    }
}
