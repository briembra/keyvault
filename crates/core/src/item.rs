use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub type ItemId = [u8; 16];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub enum ItemKind {
    #[default]
    Password,
    Card,
    SecretKey,
    Note,
}

/// Everything here is encrypted before it is written, including the name.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Item {
    pub kind: ItemKind,
    pub name: String,
    #[serde(default)]
    pub username: String,
    /// Password, secret key, card number or note text.
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub card_holder: String,
    #[serde(default)]
    pub card_expiry: String,
    /// Setup key or otpauth:// address for 6-digit sign-in codes.
    #[serde(default)]
    pub totp: String,
    /// Empty unless the user explicitly chooses to store it.
    #[serde(default)]
    pub card_cvc: String,
    /// Off by default. Only secret keys can ever be used by AI tools.
    #[serde(default)]
    pub ai_allowed: bool,
    /// Websites an AI request with this key may go to. Empty means none.
    #[serde(default)]
    pub allowed_domains: Vec<String>,
    /// Unix seconds. Set by the vault.
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub trashed_at: Option<u64>,
}

impl Item {
    pub fn new(kind: ItemKind, name: impl Into<String>, secret: impl Into<String>) -> Self {
        // Item wipes itself on drop, so struct update syntax is not allowed.
        let mut item = Self::default();
        item.kind = kind;
        item.name = name.into();
        item.secret = secret.into();
        item
    }

    pub fn usable_by_ai(&self) -> bool {
        self.kind == ItemKind::SecretKey && self.ai_allowed && self.trashed_at.is_none()
    }
}

/// Never print contents, so an item cannot end up in a log by accident.
impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Item")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}
