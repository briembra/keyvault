//! 6-digit sign-in codes (RFC 6238), as used by authenticator apps.

use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use sha1::Sha1;

const BAD: &str = "That setup key is not right. Copy it again from the website.";

/// Accepts the setup key or a whole otpauth:// address.
/// Returns the code and the seconds it stays valid.
pub fn totp(setup: &str, unix_seconds: u64) -> Result<(String, u64), &'static str> {
    let (mut key, mut digits, mut period) = (setup.trim(), 6u32, 30u64);
    if let Some(rest) = key.strip_prefix("otpauth://totp/") {
        let query = rest.split_once('?').ok_or(BAD)?.1;
        key = "";
        for pair in query.split('&') {
            let (name, value) = pair.split_once('=').ok_or(BAD)?;
            match name {
                "secret" => key = value,
                "digits" => digits = value.parse().map_err(|_| BAD)?,
                "period" => period = value.parse().map_err(|_| BAD)?,
                "algorithm" if !value.eq_ignore_ascii_case("SHA1") => {
                    return Err("This kind of code is not supported yet.")
                }
                _ => {}
            }
        }
    }
    let clean: String = key
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '='))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let bytes = BASE32_NOPAD.decode(clean.as_bytes()).map_err(|_| BAD)?;
    if bytes.is_empty() || !(6..=8).contains(&digits) || !(10..=120).contains(&period) {
        return Err(BAD);
    }

    let mut mac = Hmac::<Sha1>::new_from_slice(&bytes).map_err(|_| BAD)?;
    mac.update(&(unix_seconds / period).to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = usize::from(hash[19] & 0x0f);
    let number = u32::from_be_bytes([
        hash[offset],
        hash[offset + 1],
        hash[offset + 2],
        hash[offset + 3],
    ]) & 0x7fff_ffff;
    let code = format!(
        "{:0width$}",
        number % 10u32.pow(digits),
        width = digits as usize
    );
    Ok((code, period - unix_seconds % period))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test key from RFC 6238, "12345678901234567890" in base32.
    const RFC: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn matches_the_standard() {
        let uri = format!("otpauth://totp/x?secret={RFC}&digits=8");
        for (time, code) in [
            (59, "94287082"),
            (1_111_111_109, "07081804"),
            (2_000_000_000, "69279037"),
        ] {
            assert_eq!(totp(&uri, time).unwrap().0, code);
        }
        assert_eq!(totp(RFC, 59).unwrap(), ("287082".into(), 1));
    }

    #[test]
    fn rubbish_is_refused() {
        assert!(totp("not a key!", 0).is_err());
        assert!(totp("", 0).is_err());
    }
}
