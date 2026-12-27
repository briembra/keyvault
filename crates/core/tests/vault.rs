//! All values here are fake.

use std::path::PathBuf;

use kluisje_core::{Error, Item, ItemKind, Vault};
use rusqlite::Connection;
use tempfile::TempDir;

const PASSWORD: &str = "correct horse battery";
const NEW_PASSWORD: &str = "purple tractor sandwich";
const FAKE_KEY: &str = "sk-test-FAKE-0123456789abcdef";

fn path() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.kluisje");
    (dir, path)
}

fn key_item(name: &str) -> Item {
    let mut item = Item::new(ItemKind::SecretKey, name, FAKE_KEY);
    item.url = "https://secret-site.example".into();
    item
}

#[test]
fn items_survive_locking_and_unlocking() {
    let (_dir, path) = path();
    let (vault, _) = Vault::create(&path, PASSWORD).unwrap();
    let id = vault.add(key_item("My test key")).unwrap();
    drop(vault);

    let vault = Vault::open(&path, PASSWORD).unwrap();
    let item = vault.get(&id).unwrap();
    assert_eq!(item.secret, FAKE_KEY);
    assert_eq!(item.name, "My test key");
    assert_eq!(vault.list().unwrap().len(), 1);
}

#[test]
fn wrong_password_is_refused() {
    let (_dir, path) = path();
    Vault::create(&path, PASSWORD).unwrap();
    assert!(matches!(
        Vault::open(&path, "not the password"),
        Err(Error::WrongSecret)
    ));
}

#[test]
fn short_password_is_refused_and_leaves_no_file() {
    let (_dir, path) = path();
    assert!(matches!(
        Vault::create(&path, "short"),
        Err(Error::PasswordTooShort(_))
    ));
    assert!(!path.exists());
}

#[test]
fn an_existing_vault_is_never_overwritten() {
    let (_dir, path) = path();
    Vault::create(&path, PASSWORD).unwrap();
    assert!(matches!(
        Vault::create(&path, NEW_PASSWORD),
        Err(Error::AlreadyExists)
    ));
    assert!(Vault::open(&path, PASSWORD).is_ok());
}

#[test]
fn opening_a_missing_vault_does_not_create_one() {
    let (_dir, path) = path();
    assert!(matches!(Vault::open(&path, PASSWORD), Err(Error::NotFound)));
    assert!(!path.exists());
}

#[test]
fn recovery_code_sets_a_new_password() {
    let (_dir, path) = path();
    let (vault, code) = Vault::create(&path, PASSWORD).unwrap();
    let id = vault.add(key_item("k")).unwrap();
    drop(vault);

    // Typed sloppily, as from paper.
    let typed = format!("  {}  ", code.reveal().to_lowercase().replace('-', " "));
    Vault::recover(&path, &typed, NEW_PASSWORD).unwrap();

    assert!(Vault::open(&path, PASSWORD).is_err());
    let vault = Vault::open(&path, NEW_PASSWORD).unwrap();
    assert_eq!(vault.get(&id).unwrap().secret, FAKE_KEY);
}

#[test]
fn a_new_recovery_code_retires_the_old_one() {
    let (_dir, path) = path();
    let (vault, old) = Vault::create(&path, PASSWORD).unwrap();
    let new = vault.new_recovery_code().unwrap();
    drop(vault);

    assert!(Vault::recover(&path, old.reveal(), NEW_PASSWORD).is_err());
    assert!(Vault::recover(&path, new.reveal(), NEW_PASSWORD).is_ok());
}

#[test]
fn recovery_code_has_eight_blocks_of_four() {
    let (_dir, path) = path();
    let (_, code) = Vault::create(&path, PASSWORD).unwrap();
    let blocks: Vec<_> = code.reveal().split('-').collect();
    assert_eq!(blocks.len(), 8);
    assert!(blocks.iter().all(|b| b.len() == 4));
}

#[test]
fn nothing_readable_is_written_to_disk() {
    let (_dir, path) = path();
    let (vault, code) = Vault::create(&path, PASSWORD).unwrap();
    vault.add(key_item("Very recognisable name")).unwrap();
    drop(vault);

    let bytes = std::fs::read(&path).unwrap();
    for plain in [
        FAKE_KEY,
        PASSWORD,
        "Very recognisable name",
        "secret-site.example",
        code.reveal(),
    ] {
        assert!(
            !bytes.windows(plain.len()).any(|w| w == plain.as_bytes()),
            "found readable text in the vault file"
        );
    }
}

#[test]
fn a_changed_record_is_rejected() {
    let (_dir, path) = path();
    let (vault, _) = Vault::create(&path, PASSWORD).unwrap();
    let id = vault.add(key_item("k")).unwrap();
    drop(vault);

    let db = Connection::open(&path).unwrap();
    let mut data: Vec<u8> = db
        .query_row("SELECT data FROM items", [], |r| r.get(0))
        .unwrap();
    data[0] ^= 1;
    db.execute("UPDATE items SET data = ?1", [data]).unwrap();
    drop(db);

    let vault = Vault::open(&path, PASSWORD).unwrap();
    assert!(matches!(vault.get(&id), Err(Error::Damaged)));
}

#[test]
fn records_cannot_be_swapped() {
    let (_dir, path) = path();
    let (vault, _) = Vault::create(&path, PASSWORD).unwrap();
    let first = vault.add(key_item("first")).unwrap();
    let second = vault.add(key_item("second")).unwrap();
    drop(vault);

    let db = Connection::open(&path).unwrap();
    db.execute(
        "UPDATE items SET
           nonce = (SELECT nonce FROM items WHERE id = ?2),
           data  = (SELECT data  FROM items WHERE id = ?2)
         WHERE id = ?1",
        [first.as_slice(), second.as_slice()],
    )
    .unwrap();
    drop(db);

    let vault = Vault::open(&path, PASSWORD).unwrap();
    assert!(matches!(vault.get(&first), Err(Error::Damaged)));
}

#[test]
fn weakened_password_settings_are_rejected() {
    let (_dir, path) = path();
    Vault::create(&path, PASSWORD).unwrap();
    let db = Connection::open(&path).unwrap();
    db.execute("UPDATE key_slots SET memory_kib = 8", [])
        .unwrap();
    drop(db);
    assert!(matches!(Vault::open(&path, PASSWORD), Err(Error::Damaged)));
}

#[test]
fn trashed_items_can_be_restored() {
    let (_dir, path) = path();
    let (vault, _) = Vault::create(&path, PASSWORD).unwrap();
    let id = vault.add(key_item("k")).unwrap();

    vault.trash(&id).unwrap();
    assert!(vault.list().unwrap().is_empty());
    assert_eq!(vault.list_trash().unwrap().len(), 1);

    vault.restore(&id).unwrap();
    assert_eq!(vault.list().unwrap().len(), 1);
}

#[test]
fn ai_access_is_off_by_default_and_only_for_secret_keys() {
    let mut key = key_item("k");
    assert!(!key.usable_by_ai());
    key.ai_allowed = true;
    assert!(key.usable_by_ai());

    let mut card = Item::new(ItemKind::Card, "c", "4111111111111111");
    card.ai_allowed = true;
    assert!(!card.usable_by_ai());
}

#[test]
fn debug_output_hides_contents() {
    let text = format!("{:?}", key_item("Very recognisable name"));
    assert!(!text.contains(FAKE_KEY));
    assert!(!text.contains("recognisable"));
}

#[test]
fn a_backup_opens_with_the_same_password_and_is_not_overwritten() {
    let (dir, path) = path();
    let (vault, _) = Vault::create(&path, PASSWORD).unwrap();
    let id = vault.add(key_item("k")).unwrap();
    let copy = dir.path().join("backup.kluisje");

    vault.backup_to(&copy).unwrap();
    assert!(matches!(vault.backup_to(&copy), Err(Error::AlreadyExists)));

    let restored = Vault::open(&copy, PASSWORD).unwrap();
    assert_eq!(restored.get(&id).unwrap().secret, FAKE_KEY);
}
