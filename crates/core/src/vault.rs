use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use zeroize::Zeroizing;

use crate::crypto::{self, KdfParams, Key, KEY_LEN, SALT_LEN};
use crate::error::{Error, Result};
use crate::item::{Item, ItemId};
use crate::recovery::RecoveryCode;

pub const MIN_PASSWORD_CHARS: usize = 10;
pub const TRASH_DAYS: u64 = 30;

const FORMAT_VERSION: i64 = 1;
const SLOT_PASSWORD: &str = "password";
const SLOT_RECOVERY: &str = "recovery";
const SLOT_HELLO: &str = "hello";
const LOG_LIMIT: i64 = 500;

/// An unlocked vault. Dropping it locks it and wipes the data key.
pub struct Vault {
    db: Connection,
    id: ItemId,
    data_key: Key,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Vault(unlocked)")
    }
}

impl Vault {
    /// Makes a new vault. Show the recovery code to the user once; it is not stored.
    pub fn create(path: &Path, password: &str) -> Result<(Self, RecoveryCode)> {
        check_password(password)?;
        // create_new makes "does it exist" and "claim it" one step.
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err(Error::AlreadyExists),
            Err(e) => return Err(e.into()),
        }
        let result = Self::initialise(path, password);
        if result.is_err() {
            // Best effort: do not leave a half-made vault behind.
            let _ = std::fs::remove_file(path);
        }
        result
    }

    fn initialise(path: &Path, password: &str) -> Result<(Self, RecoveryCode)> {
        let mut db = connect(path)?;
        let id: ItemId = crypto::random()?;
        let data_key = crypto::random_key()?;
        let code = RecoveryCode::generate()?;

        let tx = db.transaction()?;
        tx.execute_batch(
            "CREATE TABLE meta (version INTEGER NOT NULL, vault_id BLOB NOT NULL);
             CREATE TABLE key_slots (
                 kind TEXT PRIMARY KEY,
                 salt BLOB NOT NULL,
                 memory_kib INTEGER NOT NULL,
                 iterations INTEGER NOT NULL,
                 lanes INTEGER NOT NULL,
                 nonce BLOB NOT NULL,
                 wrapped_key BLOB NOT NULL
             );
             CREATE TABLE items (id BLOB PRIMARY KEY, nonce BLOB NOT NULL, data BLOB NOT NULL);",
        )?;
        tx.execute(
            "INSERT INTO meta (version, vault_id) VALUES (?1, ?2)",
            params![FORMAT_VERSION, id.as_slice()],
        )?;
        write_slot(&tx, &id, SLOT_PASSWORD, password.as_bytes(), &data_key)?;
        write_slot(
            &tx,
            &id,
            SLOT_RECOVERY,
            RecoveryCode::normalize(code.reveal()).as_bytes(),
            &data_key,
        )?;
        tx.commit()?;
        ensure_tables(&db)?;

        Ok((Self { db, id, data_key }, code))
    }

    pub fn open(path: &Path, password: &str) -> Result<Self> {
        Self::unlock(path, SLOT_PASSWORD, password.as_bytes())
    }

    /// For a forgotten password: unlock with the recovery code and set a new one.
    pub fn recover(path: &Path, recovery_code: &str, new_password: &str) -> Result<Self> {
        check_password(new_password)?;
        let code = RecoveryCode::normalize(recovery_code);
        let vault = Self::unlock(path, SLOT_RECOVERY, code.as_bytes())?;
        vault.change_password(new_password)?;
        Ok(vault)
    }

    fn unlock(path: &Path, slot: &str, secret: &[u8]) -> Result<Self> {
        if !path.is_file() {
            return Err(Error::NotFound);
        }
        let db = connect(path)?;
        let (version, id): (i64, Vec<u8>) = db
            .query_row("SELECT version, vault_id FROM meta", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(|_| Error::Damaged)?;
        if version > FORMAT_VERSION {
            return Err(Error::NewerVersion);
        }
        let id: ItemId = id.try_into().map_err(|_| Error::Damaged)?;
        ensure_tables(&db)?;
        let data_key = unwrap_slot(&db, &id, slot, secret)?;
        Ok(Self { db, id, data_key })
    }

    /// Public id of the vault in this file. Not secret.
    pub fn id_of(path: &Path) -> Result<ItemId> {
        let id: Vec<u8> = connect(path)?
            .query_row("SELECT vault_id FROM meta", [], |r| r.get(0))
            .map_err(|_| Error::Damaged)?;
        id.try_into().map_err(|_| Error::Damaged)
    }

    pub fn has_hello(path: &Path) -> bool {
        path.is_file()
            && connect(path).is_ok_and(|db| {
                db.query_row(
                    "SELECT 1 FROM key_slots WHERE kind = ?1",
                    [SLOT_HELLO],
                    |_| Ok(()),
                )
                .is_ok()
            })
    }

    /// `secret` must be high-entropy and only obtainable after Windows Hello.
    pub fn open_hello(path: &Path, secret: &[u8]) -> Result<Self> {
        Self::unlock(path, SLOT_HELLO, secret)
    }

    pub fn set_hello(&self, secret: &[u8]) -> Result<()> {
        write_slot(&self.db, &self.id, SLOT_HELLO, secret, &self.data_key)
    }

    pub fn remove_hello(&self) -> Result<()> {
        self.db
            .execute("DELETE FROM key_slots WHERE kind = ?1", [SLOT_HELLO])?;
        Ok(())
    }

    /// Asks again for proof of identity while the vault is already open.
    pub fn check_password(&self, password: &str) -> bool {
        unwrap_slot(&self.db, &self.id, SLOT_PASSWORD, password.as_bytes()).is_ok()
    }

    pub fn check_hello(&self, secret: &[u8]) -> bool {
        unwrap_slot(&self.db, &self.id, SLOT_HELLO, secret).is_ok()
    }

    pub fn change_password(&self, new_password: &str) -> Result<()> {
        check_password(new_password)?;
        write_slot(
            &self.db,
            &self.id,
            SLOT_PASSWORD,
            new_password.as_bytes(),
            &self.data_key,
        )
    }

    /// Replaces the recovery code; the old paper sheet stops working.
    pub fn new_recovery_code(&self) -> Result<RecoveryCode> {
        let code = RecoveryCode::generate()?;
        write_slot(
            &self.db,
            &self.id,
            SLOT_RECOVERY,
            RecoveryCode::normalize(code.reveal()).as_bytes(),
            &self.data_key,
        )?;
        Ok(code)
    }

    pub fn add(&self, mut item: Item) -> Result<ItemId> {
        let id: ItemId = crypto::random()?;
        item.created_at = now();
        item.updated_at = item.created_at;
        item.trashed_at = None;
        let (nonce, data) = self.seal_item(&id, &item)?;
        self.db.execute(
            "INSERT INTO items (id, nonce, data) VALUES (?1, ?2, ?3)",
            params![id.as_slice(), nonce.as_slice(), data],
        )?;
        Ok(id)
    }

    pub fn get(&self, id: &ItemId) -> Result<Item> {
        let (nonce, data): (Vec<u8>, Vec<u8>) = self
            .db
            .query_row(
                "SELECT nonce, data FROM items WHERE id = ?1",
                [id.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(Error::NoSuchItem)?;
        self.open_item(id, &nonce, &data)
    }

    pub fn update(&self, id: &ItemId, mut item: Item) -> Result<()> {
        let old = self.get(id)?;
        item.created_at = old.created_at;
        item.trashed_at = old.trashed_at;
        item.updated_at = now();
        self.replace(id, &item)
    }

    /// Items that are not in the trash, sorted by name.
    pub fn list(&self) -> Result<Vec<(ItemId, Item)>> {
        self.list_where(|item| item.trashed_at.is_none())
    }

    pub fn list_trash(&self) -> Result<Vec<(ItemId, Item)>> {
        self.list_where(|item| item.trashed_at.is_some())
    }

    pub fn trash(&self, id: &ItemId) -> Result<()> {
        let mut item = self.get(id)?;
        item.trashed_at.get_or_insert_with(now);
        self.replace(id, &item)
    }

    pub fn restore(&self, id: &ItemId) -> Result<()> {
        let mut item = self.get(id)?;
        item.trashed_at = None;
        self.replace(id, &item)
    }

    /// Writes an encrypted copy of the whole vault. Never overwrites a file.
    pub fn backup_to(&self, target: &Path) -> Result<()> {
        if target.exists() {
            return Err(Error::AlreadyExists);
        }
        let target = target.to_str().ok_or(Error::NotFound)?;
        self.db.execute("VACUUM INTO ?1", [target])?;
        Ok(())
    }

    /// Permanently removes items that have been in the trash for `TRASH_DAYS`.
    pub fn purge_expired_trash(&self) -> Result<usize> {
        self.purge_trashed_before(now().saturating_sub(TRASH_DAYS * 24 * 60 * 60))
    }

    fn purge_trashed_before(&self, cutoff: u64) -> Result<usize> {
        let mut removed = 0;
        for (id, item) in self.list_trash()? {
            if item.trashed_at.is_some_and(|at| at <= cutoff) {
                removed += self
                    .db
                    .execute("DELETE FROM items WHERE id = ?1", [id.as_slice()])?;
            }
        }
        Ok(removed)
    }

    /// Settings are encrypted too, so editing the file cannot switch AI access on.
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        let row: Option<(Vec<u8>, Vec<u8>)> = self
            .db
            .query_row(
                "SELECT nonce, data FROM settings WHERE key = ?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((nonce, data)) = row else {
            return Ok(None);
        };
        let plain = crypto::open(&self.data_key, &nonce, &data, &self.aad("setting", key))?;
        String::from_utf8(plain.to_vec())
            .map(Some)
            .map_err(|_| Error::Damaged)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let (nonce, data) =
            crypto::seal(&self.data_key, value.as_bytes(), &self.aad("setting", key))?;
        self.db.execute(
            "INSERT OR REPLACE INTO settings (key, nonce, data) VALUES (?1, ?2, ?3)",
            params![key, nonce.as_slice(), data],
        )?;
        Ok(())
    }

    /// Adds a line to the encrypted activity log.
    pub fn add_log(&self, line: &str) -> Result<()> {
        let plain = serde_json::to_vec(&(now(), line)).map_err(|_| Error::Damaged)?;
        let (nonce, data) = crypto::seal(&self.data_key, &plain, &self.aad("log", ""))?;
        self.db.execute(
            "INSERT INTO log (nonce, data) VALUES (?1, ?2)",
            params![nonce.as_slice(), data],
        )?;
        self.db.execute(
            "DELETE FROM log WHERE id <= (SELECT MAX(id) FROM log) - ?1",
            [LOG_LIMIT],
        )?;
        Ok(())
    }

    /// Newest first: (unix seconds, text).
    pub fn log(&self) -> Result<Vec<(u64, String)>> {
        let mut query = self
            .db
            .prepare("SELECT nonce, data FROM log ORDER BY id DESC")?;
        let rows = query.query_map([], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        let mut lines = Vec::new();
        for row in rows {
            let (nonce, data) = row?;
            let plain = crypto::open(&self.data_key, &nonce, &data, &self.aad("log", ""))?;
            lines.push(serde_json::from_slice(&plain).map_err(|_| Error::Damaged)?);
        }
        Ok(lines)
    }

    fn aad(&self, table: &str, key: &str) -> Vec<u8> {
        [table.as_bytes(), b":", &self.id, key.as_bytes()].concat()
    }

    fn list_where(&self, keep: impl Fn(&Item) -> bool) -> Result<Vec<(ItemId, Item)>> {
        let mut query = self.db.prepare("SELECT id, nonce, data FROM items")?;
        let rows = query.query_map([], |r| {
            Ok((
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })?;
        let mut items = Vec::new();
        for row in rows {
            let (id, nonce, data) = row?;
            let id: ItemId = id.try_into().map_err(|_| Error::Damaged)?;
            let item = self.open_item(&id, &nonce, &data)?;
            if keep(&item) {
                items.push((id, item));
            }
        }
        items.sort_by_cached_key(|(_, item)| item.name.to_lowercase());
        Ok(items)
    }

    fn replace(&self, id: &ItemId, item: &Item) -> Result<()> {
        let (nonce, data) = self.seal_item(id, item)?;
        self.db.execute(
            "UPDATE items SET nonce = ?2, data = ?3 WHERE id = ?1",
            params![id.as_slice(), nonce.as_slice(), data],
        )?;
        Ok(())
    }

    fn seal_item(&self, id: &ItemId, item: &Item) -> Result<([u8; 24], Vec<u8>)> {
        let plain = Zeroizing::new(serde_json::to_vec(item).map_err(|_| Error::Damaged)?);
        crypto::seal(&self.data_key, &plain, &item_aad(&self.id, id))
    }

    fn open_item(&self, id: &ItemId, nonce: &[u8], data: &[u8]) -> Result<Item> {
        let plain = crypto::open(&self.data_key, nonce, data, &item_aad(&self.id, id))?;
        serde_json::from_slice(&plain).map_err(|_| Error::Damaged)
    }
}

fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(Error::PasswordTooShort(MIN_PASSWORD_CHARS));
    }
    Ok(())
}

fn connect(path: &Path) -> Result<Connection> {
    // Without SQLITE_OPEN_CREATE, opening never makes an empty file.
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(path, flags)?;
    db.pragma_update(None, "secure_delete", "ON")?;
    Ok(db)
}

/// Tables added after the first format; creating them again is harmless.
fn ensure_tables(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, nonce BLOB NOT NULL, data BLOB NOT NULL);
         CREATE TABLE IF NOT EXISTS log (id INTEGER PRIMARY KEY AUTOINCREMENT, nonce BLOB NOT NULL, data BLOB NOT NULL);",
    )?;
    Ok(())
}

fn unwrap_slot(db: &Connection, id: &ItemId, slot: &str, secret: &[u8]) -> Result<Key> {
    let (salt, kdf, nonce, wrapped) = db
        .query_row(
            "SELECT salt, memory_kib, iterations, lanes, nonce, wrapped_key
             FROM key_slots WHERE kind = ?1",
            [slot],
            |r| {
                let kdf = KdfParams {
                    memory_kib: r.get(1)?,
                    iterations: r.get(2)?,
                    lanes: r.get(3)?,
                };
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    kdf,
                    r.get::<_, Vec<u8>>(4)?,
                    r.get::<_, Vec<u8>>(5)?,
                ))
            },
        )
        .map_err(|_| Error::Damaged)?;

    let wrapping_key = crypto::derive_key(secret, &salt, kdf)?;
    let plain = crypto::open(&wrapping_key, &nonce, &wrapped, &slot_aad(id, slot))
        .map_err(|_| Error::WrongSecret)?;
    if plain.len() != KEY_LEN {
        return Err(Error::Damaged);
    }
    let mut data_key = Zeroizing::new([0u8; KEY_LEN]);
    data_key.copy_from_slice(&plain);
    Ok(data_key)
}

fn write_slot(
    db: &Connection,
    vault_id: &ItemId,
    slot: &str,
    secret: &[u8],
    data_key: &Key,
) -> Result<()> {
    let salt: [u8; SALT_LEN] = crypto::random()?;
    let kdf = KdfParams::DEFAULT;
    let wrapping_key = crypto::derive_key(secret, &salt, kdf)?;
    let (nonce, wrapped) = crypto::seal(
        &wrapping_key,
        data_key.as_slice(),
        &slot_aad(vault_id, slot),
    )?;
    db.execute(
        "INSERT OR REPLACE INTO key_slots
         (kind, salt, memory_kib, iterations, lanes, nonce, wrapped_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            slot,
            salt.as_slice(),
            kdf.memory_kib,
            kdf.iterations,
            kdf.lanes,
            nonce.as_slice(),
            wrapped
        ],
    )?;
    Ok(())
}

fn slot_aad(vault_id: &ItemId, slot: &str) -> Vec<u8> {
    [b"slot:".as_slice(), vault_id, slot.as_bytes()].concat()
}

fn item_aad(vault_id: &ItemId, item_id: &ItemId) -> Vec<u8> {
    [b"item:".as_slice(), vault_id, item_id].concat()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::ItemKind;

    #[test]
    fn trash_is_purged_only_after_the_cutoff() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, _) =
            Vault::create(&dir.path().join("v.kluisje"), "correct horse battery").unwrap();
        let id = vault.add(Item::new(ItemKind::Note, "n", "x")).unwrap();
        vault.trash(&id).unwrap();

        assert_eq!(vault.purge_expired_trash().unwrap(), 0);
        assert_eq!(vault.purge_trashed_before(u64::MAX).unwrap(), 1);
        assert!(matches!(vault.get(&id), Err(Error::NoSuchItem)));
    }
}
