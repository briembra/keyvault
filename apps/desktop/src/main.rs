// No black console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! The window only ever receives a secret when the user presses "Show".
//! Copying happens here, so the value does not pass through the screen code.

mod ai;
mod connect;
mod easy;
mod graph;
mod keyfile;

use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use arboard::{Clipboard, SetExtWindows};
use kluisje_core::{Item, ItemId, ItemKind, Vault};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

const CLIPBOARD_SECONDS: u64 = 30;

struct App {
    path: PathBuf,
    session: Mutex<Session>,
}

#[derive(Default)]
struct Session {
    vault: Option<Vault>,
    /// What we last put on the clipboard, so we only clear our own text.
    copied: Option<Zeroizing<String>>,
    permissions: ai::Permissions,
    easy: easy::Easy,
}

impl Session {
    fn open(&mut self, vault: Vault) {
        // Old trash is removed on unlock. A failure here must not block the user.
        let _ = vault.purge_expired_trash();
        self.vault = Some(vault);
    }

    fn clear_clipboard(&mut self) {
        if let Some(ours) = self.copied.take() {
            if let Ok(mut clipboard) = Clipboard::new() {
                if clipboard.get_text().is_ok_and(|now| now == *ours) {
                    let _ = clipboard.clear();
                }
            }
        }
    }
}

type Reply<T> = Result<T, String>;

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl App {
    fn session(&self) -> std::sync::MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with_vault<T>(&self, work: impl FnOnce(&Vault) -> kluisje_core::Result<T>) -> Reply<T> {
        match &self.session().vault {
            Some(vault) => work(vault).map_err(text),
            None => Err("Your safe is locked.".into()),
        }
    }
}

fn to_hex(id: &ItemId) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(id: &str) -> Reply<ItemId> {
    let bad = || "That item no longer exists.".to_string();
    if id.len() != 32 || !id.is_ascii() {
        return Err(bad());
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&id[i * 2..i * 2 + 2], 16).map_err(|_| bad())?;
    }
    Ok(out)
}

/// An item as the screen sees it: everything except the secret.
#[derive(Serialize)]
struct Shown {
    id: String,
    kind: ItemKind,
    name: String,
    username: String,
    url: String,
    notes: String,
    card_holder: String,
    card_expiry: String,
    has_totp: bool,
    ai_allowed: bool,
    allowed_domains: Vec<String>,
}

impl Shown {
    fn new(id: &ItemId, item: &Item) -> Self {
        Self {
            id: to_hex(id),
            kind: item.kind,
            name: item.name.clone(),
            username: item.username.clone(),
            url: item.url.clone(),
            notes: item.notes.clone(),
            card_holder: item.card_holder.clone(),
            card_expiry: item.card_expiry.clone(),
            has_totp: !item.totp.is_empty(),
            ai_allowed: item.ai_allowed,
            allowed_domains: item.allowed_domains.clone(),
        }
    }
}

#[derive(Deserialize)]
struct Form {
    kind: ItemKind,
    name: String,
    username: String,
    /// Empty while editing means: keep the current one.
    secret: String,
    url: String,
    notes: String,
    card_holder: String,
    card_expiry: String,
    /// Empty while editing means: keep it.
    totp: String,
    remove_totp: bool,
    ai_allowed: bool,
    /// Separated by spaces or commas.
    domains: String,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    New,
    Locked,
    Open,
}

// The commands below are async so the slow password work does not freeze the window.

/// Opens the safe with its stored key when there is one.
#[tauri::command(async)]
fn status(app: State<App>) -> Status {
    let mut session = app.session();
    if session.vault.is_none() {
        if !app.path.is_file() {
            return Status::New;
        }
        match keyfile::load(&app.path).and_then(|key| Vault::open(&app.path, &key).ok()) {
            Some(vault) => session.open(vault),
            None => return Status::Locked,
        }
    }
    Status::Open
}

#[tauri::command(async)]
fn create(app: State<App>) -> Reply<()> {
    let mut session = app.session();
    if app.path.exists() {
        return Err("There is already a safe on this computer.".into());
    }
    let vault = keyfile::replace(&app.path, |password| {
        Vault::create(&app.path, password)
            .map(|(vault, _)| vault)
            .map_err(text)
    })?;
    // AI access starts on: every request still asks, and no key is wired yet.
    vault.set_setting("ai", "on").map_err(text)?;
    session.open(vault);
    Ok(())
}

/// For a safe made with a sentence. From now on it opens by itself.
#[tauri::command(async)]
fn unlock(app: State<App>, password: String) -> Reply<()> {
    let password = Zeroizing::new(password);
    let vault = Vault::open(&app.path, &password).map_err(text)?;
    keyfile::adopt(&vault, &app.path)?;
    app.session().open(vault);
    Ok(())
}

/// With the code from the recovery sheet, for example on a new computer.
#[tauri::command(async)]
fn recover(app: State<App>, code: String) -> Reply<()> {
    let code = Zeroizing::new(code);
    let vault = keyfile::replace(&app.path, |password| {
        Vault::recover(&app.path, &code, password).map_err(text)
    })?;
    app.session().open(vault);
    Ok(())
}

/// For when the first recovery sheet was never saved.
#[tauri::command(async)]
fn new_code(app: State<App>) -> Reply<String> {
    app.with_vault(|v| v.new_recovery_code().map(|c| c.reveal().to_string()))
}

#[tauri::command]
fn items(app: State<App>, trash: bool) -> Reply<Vec<Shown>> {
    app.with_vault(|v| {
        let list = if trash { v.list_trash()? } else { v.list()? };
        Ok(list.iter().map(|(id, item)| Shown::new(id, item)).collect())
    })
}

#[tauri::command]
fn save(app: State<App>, id: Option<String>, form: Form) -> Reply<()> {
    if form.name.trim().is_empty() {
        return Err("Please give it a name.".into());
    }
    if id.is_none() && form.secret.is_empty() {
        return Err("Please fill in the secret part.".into());
    }
    let id = id.as_deref().map(from_hex).transpose()?;
    if !form.totp.trim().is_empty() {
        kluisje_core::totp(&form.totp, 0).map_err(text)?;
    }

    let ai = form.ai_allowed && form.kind == ItemKind::SecretKey;
    let mut domains = Vec::new();
    for entry in form
        .domains
        .split([' ', ',', '\n'])
        .filter(|e| !e.is_empty())
    {
        let mut domain = kluisje_broker::normalize_domain(entry)
            .ok_or_else(|| format!("\"{entry}\" is not a website address."))?;
        // A new key gets the whole website. A recognised maker stays exact.
        if id.is_none()
            && kluisje_core::detect(&form.secret).is_none_or(|found| found.domain != domain)
        {
            domain = kluisje_broker::site_of(entry).unwrap_or(domain);
        }
        domains.push(domain);
    }
    if ai && domains.is_empty() {
        return Err("Name the website this key may be sent to.".into());
    }
    // Giving AI more reach needs fresh proof, so a program cannot click it open.
    if ai {
        let old = match &id {
            Some(id) => Some(app.with_vault(|v| v.get(id))?),
            None => None,
        };
        let widens = old.is_none_or(|old| {
            !old.ai_allowed || domains.iter().any(|d| !old.allowed_domains.contains(d))
        });
        // A new, recognised key wired to its own maker needs no extra proof.
        let only_home = id.is_none()
            && kluisje_core::detect(&form.secret).is_some_and(|found| domains == [found.domain]);
        if widens && !only_home && !app.session().permissions.take_proof() {
            return Err("Please confirm it is you first.".into());
        }
    }

    app.with_vault(|v| {
        let mut item = match &id {
            Some(id) => v.get(id)?,
            None => Item::default(),
        };
        item.ai_allowed = ai;
        if form.remove_totp {
            item.totp.clear();
        } else if !form.totp.trim().is_empty() {
            item.totp = form.totp.trim().to_string();
        }
        item.allowed_domains = if ai { domains } else { Vec::new() };
        item.kind = form.kind;
        item.name = form.name.trim().to_string();
        item.username = form.username;
        item.url = form.url.trim().to_string();
        item.notes = form.notes;
        item.card_holder = form.card_holder;
        item.card_expiry = form.card_expiry;
        if !form.secret.is_empty() {
            item.secret = form.secret;
        }
        match &id {
            Some(id) => v.update(id, item),
            None => v.add(item).map(|_| ()),
        }
    })
}

#[tauri::command]
fn reveal(app: State<App>, id: String) -> Reply<String> {
    let id = from_hex(&id)?;
    app.with_vault(|v| Ok(v.get(&id)?.secret.clone()))
}

#[tauri::command]
fn copy(handle: AppHandle, app: State<App>, id: String, what: String) -> Reply<u64> {
    let value = match what.as_str() {
        "code" => Some(Zeroizing::new(easy::code(app.clone(), id.clone())?.0)),
        _ => None,
    };
    let id = from_hex(&id)?;
    let value = match value {
        Some(code) => code,
        None => app.with_vault(|v| {
            let item = v.get(&id)?;
            Ok(Zeroizing::new(if what == "username" {
                item.username.clone()
            } else {
                item.secret.clone()
            }))
        })?,
    };

    Clipboard::new()
        .and_then(|mut c| {
            c.set()
                .exclude_from_history()
                .exclude_from_cloud()
                .text(value.as_str())
        })
        .map_err(|_| "Copying did not work. Please try again.".to_string())?;
    app.session().copied = Some(value.clone());

    thread::spawn(move || {
        thread::sleep(Duration::from_secs(CLIPBOARD_SECONDS));
        let app = handle.state::<App>();
        let mut session = app.session();
        // A newer copy has its own timer.
        if session.copied.as_ref() == Some(&value) {
            session.clear_clipboard();
        }
    });
    Ok(CLIPBOARD_SECONDS)
}

#[tauri::command]
fn open_website(app: State<App>, id: String) -> Reply<()> {
    let id = from_hex(&id)?;
    let url = app.with_vault(|v| Ok(v.get(&id)?.url.clone()))?;
    // Only web addresses: never let a stored value start a program.
    let lower = url.to_ascii_lowercase();
    let full = if lower.starts_with("https://") || lower.starts_with("http://") {
        url
    } else if !url.contains(':') && !url.contains('\\') && url.contains('.') {
        format!("https://{url}")
    } else {
        return Err("That does not look like a website address.".into());
    };
    open::that_detached(full).map_err(|_| "Your browser could not be opened.".into())
}

#[tauri::command]
fn trash(app: State<App>, id: String) -> Reply<()> {
    let id = from_hex(&id)?;
    app.with_vault(|v| v.trash(&id))
}

#[tauri::command]
fn restore(app: State<App>, id: String) -> Reply<()> {
    let id = from_hex(&id)?;
    app.with_vault(|v| v.restore(&id))
}

/// Returns false when the user closed the file window.
#[tauri::command(async)]
fn backup(app: State<App>) -> Reply<bool> {
    let Some(target) = rfd::FileDialog::new()
        .set_title("Save a backup")
        .set_file_name("my-safe-backup.kluisje")
        .add_filter("Keyvault safe", &["kluisje"])
        .save_file()
    else {
        return Ok(false);
    };
    if target.exists() {
        return Err("That file already exists. Please choose a new name.".into());
    }
    app.with_vault(|v| v.backup_to(&target))?;
    Ok(true)
}

/// Only possible while there is no safe yet, so nothing can be overwritten.
#[tauri::command(async)]
fn restore_backup(app: State<App>) -> Reply<bool> {
    let Some(source) = rfd::FileDialog::new()
        .set_title("Choose your backup")
        .add_filter("Keyvault safe", &["kluisje"])
        .pick_file()
    else {
        return Ok(false);
    };
    if app.path.exists() {
        return Err("There is already a safe on this computer.".into());
    }
    std::fs::copy(source, &app.path).map_err(|_| "The backup could not be read.".to_string())?;
    Ok(true)
}

fn vault_path(handle: &AppHandle) -> Result<PathBuf, Box<dyn std::error::Error>> {
    // Lets developers test with a throwaway safe. Not available in release builds.
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("KLUISJE_VAULT") {
        return Ok(path.into());
    }
    let dir = handle.path().app_local_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("safe.kluisje"))
}

fn main() {
    // Started by an AI tool: speak MCP and show no window.
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        kluisje_broker::mcp::serve();
        return;
    }
    tauri::Builder::default()
        .setup(|tauri_app| {
            let path = vault_path(tauri_app.handle())?;
            tauri_app.manage(App {
                path,
                session: Mutex::default(),
            });
            ai::start(tauri_app.handle().clone());
            connect::automatic(tauri_app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status,
            create,
            unlock,
            recover,
            new_code,
            items,
            save,
            reveal,
            copy,
            open_website,
            trash,
            restore,
            backup,
            restore_backup,
            ai::ai_state,
            graph::layout_get,
            graph::layout_save,
            graph::set_reach,
            connect::connections,
            connect::set_connected,
            ai::set_ai,
            ai::pending,
            ai::answer,
            ai::prove,
            easy::recognise,
            easy::code,
            easy::import,
            easy::delete_imported,
            easy::scan_folder,
            easy::save_found,
            easy::health_check,
            easy::leak_check
        ])
        .build(tauri::generate_context!())
        .expect("Keyvault could not start")
        .run(|handle, event| {
            if let tauri::RunEvent::Exit = event {
                handle.state::<App>().session().clear_clipboard();
            }
        });
}
