//! Structured localization keys returned by domain logic.
//!
//! The crate never embeds user-facing prose. Functions return [`Message`] (or
//! typed message enums) so the UI layer can resolve them through the existing
//! i18n store. Keys that do not yet exist in the shipped locale files are
//! documented in the crate README as parity work.

use std::collections::BTreeMap;

/// A translation key plus interpolation parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub key: String,
    pub params: BTreeMap<String, String>,
}

impl Message {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            params: BTreeMap::new(),
        }
    }

    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.insert(name.into(), value.into());
        self
    }

    /// Resolves this message with a caller-supplied translator.
    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        translate(self)
    }
}

/// Render a sequence of messages and join them with a separator.
///
/// Used for the v0.3.3 comma-separated descriptor reasons and spy target lists.
pub fn render_joined(
    messages: &[Message],
    separator: &str,
    translate: &dyn Fn(&Message) -> String,
) -> String {
    messages
        .iter()
        .map(|message| message.render(translate))
        .collect::<Vec<_>>()
        .join(separator)
}

/// Render a list where each item is itself a composed message.
pub fn render_nested(
    key: &str,
    param: &str,
    items: &[Message],
    separator: &str,
    translate: &dyn Fn(&Message) -> String,
) -> String {
    let joined = render_joined(items, separator, translate);
    Message::new(key)
        .param(param, joined)
        .render(translate)
}
