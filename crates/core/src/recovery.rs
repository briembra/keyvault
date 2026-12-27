use std::fmt;

use zeroize::Zeroizing;

use crate::crypto;
use crate::error::Result;

/// Crockford base32: no I, L, O or U, so it is easy to read from paper.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const BYTES: usize = 20;

/// 160 random bits, printed as 8 blocks of 4 characters.
pub struct RecoveryCode(Zeroizing<String>);

impl RecoveryCode {
    pub(crate) fn generate() -> Result<Self> {
        let bytes = Zeroizing::new(crypto::random::<BYTES>()?);
        let mut text = Zeroizing::new(String::with_capacity(40));
        let (mut buffer, mut bits, mut count) = (0u32, 0u32, 0u32);
        for &byte in bytes.iter() {
            buffer = (buffer << 8) | u32::from(byte);
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                if count > 0 && count % 4 == 0 {
                    text.push('-');
                }
                text.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
                count += 1;
            }
        }
        Ok(Self(text))
    }

    /// The text to print for the user.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// Forgive the usual typing mistakes: case, spaces, dashes, O/0 and I/L/1.
    pub(crate) fn normalize(input: &str) -> Zeroizing<String> {
        Zeroizing::new(
            input
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .map(|c| match c.to_ascii_uppercase() {
                    'O' => '0',
                    'I' | 'L' => '1',
                    other => other,
                })
                .collect(),
        )
    }
}

impl fmt::Debug for RecoveryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryCode(hidden)")
    }
}
