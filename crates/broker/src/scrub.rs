use data_encoding::{BASE64, BASE64URL, BASE64URL_NOPAD, BASE64_NOPAD, HEXLOWER, HEXUPPER};

const HIDDEN: &str = "[hidden by Keyvault]";

/// Removes a secret, also in its common encodings. A determined program can
/// still encode it some other way; this is a safety net, not a guarantee.
pub fn scrub(text: &str, secrets: &[&str]) -> String {
    let mut forms = Vec::new();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        let bytes = secret.as_bytes();
        forms.extend([
            secret.to_string(),
            BASE64.encode(bytes),
            BASE64_NOPAD.encode(bytes),
            BASE64URL.encode(bytes),
            BASE64URL_NOPAD.encode(bytes),
            HEXLOWER.encode(bytes),
            HEXUPPER.encode(bytes),
            url::form_urlencoded::byte_serialize(bytes).collect(),
        ]);
        if let Ok(json) = serde_json::to_string(secret) {
            forms.push(json[1..json.len() - 1].to_string());
        }
    }
    // Longest first, so a padded form is not left with a stray "=".
    forms.sort_by_key(|f| std::cmp::Reverse(f.len()));
    forms
        .iter()
        .fold(text.to_string(), |out, form| out.replace(form, HIDDEN))
}

/// Filters first and shortens afterwards, so no half secret survives the cut.
pub(crate) fn scrub_and_cap(bytes: &[u8], secrets: &[&str]) -> String {
    const MAX: usize = 100_000;
    let mut out = scrub(&String::from_utf8_lossy(bytes), secrets);
    if out.len() > MAX {
        let mut end = MAX;
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
        out.push_str("\n[cut off: too long]");
    }
    out
}
