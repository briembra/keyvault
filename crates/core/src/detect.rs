//! Guess what a pasted value is, to fill in the form for the user.

use serde::Serialize;

use crate::item::ItemKind;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Detected {
    pub kind: ItemKind,
    pub name: &'static str,
    /// Where such a key is normally sent; empty when unknown.
    pub domain: &'static str,
}

/// Prefix, minimum length, name, domain. Longer prefixes come first.
const KEYS: [(&str, usize, &str, &str); 11] = [
    ("sk-ant-", 20, "Anthropic key", "api.anthropic.com"),
    ("sk-", 16, "OpenAI key", "api.openai.com"),
    ("sk_live_", 16, "Stripe live key", "api.stripe.com"),
    ("sk_test_", 16, "Stripe test key", "api.stripe.com"),
    ("rk_live_", 16, "Stripe restricted key", "api.stripe.com"),
    ("github_pat_", 20, "GitHub key", "api.github.com"),
    ("ghp_", 20, "GitHub key", "api.github.com"),
    ("gho_", 20, "GitHub key", "api.github.com"),
    ("xoxb-", 20, "Slack key", "slack.com"),
    ("AKIA", 20, "Amazon (AWS) key id", ""),
    (
        "AIza",
        30,
        "Google key",
        "generativelanguage.googleapis.com",
    ),
];

pub fn detect(value: &str) -> Option<Detected> {
    let value = value.trim();
    let found = |kind, name, domain| Some(Detected { kind, name, domain });

    if !value.contains(char::is_whitespace) {
        for (prefix, min, name, domain) in KEYS {
            if value.starts_with(prefix) && value.len() >= min {
                return found(ItemKind::SecretKey, name, domain);
            }
        }
    }
    if is_card_number(value) {
        return found(ItemKind::Card, "Bank card", "");
    }
    if is_iban(value) {
        return found(ItemKind::Note, "Bank account (IBAN)", "");
    }
    None
}

fn is_card_number(value: &str) -> bool {
    if !value
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
    {
        return false;
    }
    let digits: Vec<u32> = value.chars().filter_map(|c| c.to_digit(10)).collect();
    // Luhn check.
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| match i % 2 {
            0 => d,
            _ if d > 4 => d * 2 - 9,
            _ => d * 2,
        })
        .sum();
    (12..=19).contains(&digits.len()) && sum.is_multiple_of(10)
}

fn is_iban(value: &str) -> bool {
    let compact: Vec<char> = value
        .chars()
        .filter(|c| *c != ' ')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let shaped = (15..=34).contains(&compact.len())
        && compact.iter().all(char::is_ascii_alphanumeric)
        && compact[..2].iter().all(char::is_ascii_alphabetic)
        && compact[2..4].iter().all(char::is_ascii_digit);
    if !shaped {
        return false;
    }
    // ISO 13616: move the first four to the end, letters count as 10..35, mod 97.
    compact[4..]
        .iter()
        .chain(&compact[..4])
        .filter_map(|c| c.to_digit(36))
        .fold(0u32, |rest, d| {
            (rest * if d > 9 { 100 } else { 10 } + d) % 97
        })
        == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_common_values() {
        let name = |v| detect(v).map(|d| d.name);
        assert_eq!(name("sk-ant-FAKE0000000000000000"), Some("Anthropic key"));
        assert_eq!(name("sk-FAKE000000000000000000"), Some("OpenAI key"));
        assert_eq!(name("4111 1111 1111 1111"), Some("Bank card"));
        assert_eq!(name("NL91 ABNA 0417 1643 00"), Some("Bank account (IBAN)"));
        assert_eq!(name("4111 1111 1111 1112"), None);
        assert_eq!(name("my holiday password"), None);
        assert_eq!(name("sk-short"), None);
    }
}
