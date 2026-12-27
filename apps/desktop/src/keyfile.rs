//! The safe opens without a sentence. Its password is random and stored next to
//! it, encrypted by Windows for this user account (DPAPI).
//!
//! That means: a copied safe file is useless on another computer, but any program
//! running as this user can ask Windows to decrypt the key. The user chose this.

use std::path::{Path, PathBuf};
use std::{fs, ptr, slice};

use data_encoding::BASE32_NOPAD;
use kluisje_core::Vault;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use zeroize::{Zeroize, Zeroizing};

fn file(safe: &Path) -> PathBuf {
    safe.with_extension("key")
}

fn crypt(input: &[u8], protect: bool) -> Option<Zeroizing<Vec<u8>>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(input.len()).ok()?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: `source` points at `input` for the whole call, and Windows only
    // reads it. On success `out` is a buffer of `cbData` bytes that we copy,
    // wipe and free exactly once.
    unsafe {
        if protect {
            CryptProtectData(
                &source,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &source,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .ok()?;
        let bytes = slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Some(copy)
    }
}

/// The stored password, or nothing when there is none for this Windows account.
pub(crate) fn load(safe: &Path) -> Option<Zeroizing<String>> {
    let plain = crypt(&fs::read(file(safe)).ok()?, false)?;
    String::from_utf8(plain.to_vec()).ok().map(Zeroizing::new)
}

/// Makes a new random password, stores it, and lets `apply` put it on the safe.
/// The file is written first, so a safe never gets a password that exists nowhere.
/// When `apply` fails the previous file is put back.
pub(crate) fn replace<T>(
    safe: &Path,
    apply: impl FnOnce(&str) -> Result<T, String>,
) -> Result<T, String> {
    let failed = || "The key for your safe could not be saved.".to_string();
    let mut random = Zeroizing::new([0u8; 32]);
    getrandom::fill(random.as_mut_slice()).map_err(|_| failed())?;
    let password = Zeroizing::new(BASE32_NOPAD.encode(random.as_slice()));
    let sealed = crypt(password.as_bytes(), true).ok_or_else(failed)?;

    let path = file(safe);
    let before = fs::read(&path).ok();
    fs::write(&path, sealed.as_slice()).map_err(|_| failed())?;
    apply(&password).inspect_err(|_| {
        let _ = match &before {
            Some(old) => fs::write(&path, old),
            None => fs::remove_file(&path),
        };
    })
}

/// Turns a safe that still has a sentence into one that opens by itself.
pub(crate) fn adopt(vault: &Vault, safe: &Path) -> Result<(), String> {
    replace(safe, |password| {
        vault.change_password(password).map_err(|e| e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_key_opens_the_safe_and_is_not_readable_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let safe = dir.path().join("test.kluisje");
        let (vault, _) = Vault::create(&safe, "fake old sentence").unwrap();
        adopt(&vault, &safe).unwrap();
        drop(vault);

        let password = load(&safe).unwrap();
        assert!(Vault::open(&safe, &password).is_ok());
        assert!(Vault::open(&safe, "fake old sentence").is_err());
        let on_disk = fs::read(file(&safe)).unwrap();
        assert!(!on_disk
            .windows(password.len())
            .any(|w| w == password.as_bytes()));
    }

    #[test]
    fn a_failed_change_keeps_the_old_key() {
        let dir = tempfile::tempdir().unwrap();
        let safe = dir.path().join("test.kluisje");
        replace(&safe, |_| Ok(())).unwrap();
        let first = load(&safe).unwrap();
        assert!(replace::<()>(&safe, |_| Err("no".into())).is_err());
        assert_eq!(*load(&safe).unwrap(), *first);
    }
}
