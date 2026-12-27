//! What happens when an AI tool wants to use a key: check, ask the user, log.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use kluisje_broker::{Ask, Config, Host, Key};
use kluisje_core::Vault;
use serde::Serialize;
use tauri::{AppHandle, Manager, State, UserAttentionType};
use zeroize::Zeroizing;

use crate::{text, App, Reply, Session};

const ANSWER_WITHIN: Duration = Duration::from_secs(120);
const ONE_HOUR: Duration = Duration::from_secs(60 * 60);
/// After "No", do not let a tool nag with the same question.
const QUIET_AFTER_NO: Duration = Duration::from_secs(30);
const PROOF_VALID: Duration = Duration::from_secs(60);

pub(crate) struct Pending {
    id: u64,
    ask: Ask,
    reply: mpsc::Sender<bool>,
}

/// Permissions that only live while the safe is open.
#[derive(Default)]
pub(crate) struct Permissions {
    /// Key name and website allowed for one hour.
    hour: Vec<(String, String, Instant)>,
    refused: Vec<(Vec<String>, String, Instant)>,
    pub(crate) pending: Option<Pending>,
    next_id: u64,
    proved_at: Option<Instant>,
}

impl Permissions {
    fn granted(&self, ask: &Ask) -> bool {
        !ask.is_command
            && ask.keys.iter().all(|key| {
                self.hour
                    .iter()
                    .any(|(k, h, t)| k == key && *h == ask.host && t.elapsed() < ONE_HOUR)
            })
    }

    fn recently_refused(&self, ask: &Ask) -> bool {
        self.refused
            .iter()
            .any(|(k, h, t)| *k == ask.keys && *h == ask.host && t.elapsed() < QUIET_AFTER_NO)
    }

    /// True once, shortly after the user proved who they are.
    pub(crate) fn take_proof(&mut self) -> bool {
        self.proved_at
            .take()
            .is_some_and(|t| t.elapsed() < PROOF_VALID)
    }
}

pub(crate) fn setting_on(vault: &Vault, name: &str) -> bool {
    vault
        .setting(name)
        .is_ok_and(|v| v.as_deref() == Some("on"))
}

fn turn_everything_off(session: &mut Session, who: &str) {
    session.permissions = Permissions::default();
    if let Some(vault) = &session.vault {
        let _ = vault.set_setting("ai", "off");
        let _ = vault.set_setting("commands", "off");
        let _ = vault.add_log(&format!("{who} turned off all AI access."));
    }
}

struct BrokerHost(AppHandle);

impl Host for BrokerHost {
    fn keys(&self) -> Result<Vec<Key>, String> {
        let app = self.0.state::<App>();
        let session = app.session();
        let vault = session
            .vault
            .as_ref()
            .ok_or("Keyvault is locked. Ask the user to open it.")?;
        if !setting_on(vault, "ai") {
            return Err("AI access is switched off in Keyvault.".into());
        }
        Ok(vault
            .list()
            .map_err(text)?
            .iter()
            .filter(|(_, item)| item.usable_by_ai())
            .map(|(_, item)| Key {
                name: item.name.clone(),
                domains: item.allowed_domains.clone(),
                secret: Zeroizing::new(item.secret.clone()),
            })
            .collect())
    }

    fn commands_enabled(&self) -> bool {
        let app = self.0.state::<App>();
        let session = app.session();
        session
            .vault
            .as_ref()
            .is_some_and(|v| setting_on(v, "commands"))
    }

    fn approve(&self, ask: &Ask) -> bool {
        let app = self.0.state::<App>();
        let (reply, answered) = mpsc::channel();
        let id = {
            let mut session = app.session();
            if session.vault.is_none() {
                return false;
            }
            let permissions = &mut session.permissions;
            if permissions.granted(ask) {
                return true;
            }
            // One question at a time.
            if permissions.recently_refused(ask) || permissions.pending.is_some() {
                return false;
            }
            permissions.next_id += 1;
            let id = permissions.next_id;
            permissions.pending = Some(Pending {
                id,
                ask: ask.clone(),
                reply,
            });
            id
        };

        let window = self.0.get_webview_window("main");
        if let Some(window) = &window {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_always_on_top(true);
            let _ = window.set_focus();
            let _ = window.request_user_attention(Some(UserAttentionType::Critical));
        }
        let allowed = answered.recv_timeout(ANSWER_WITHIN).unwrap_or(false);
        if let Some(window) = &window {
            let _ = window.set_always_on_top(false);
        }

        let mut session = app.session();
        if session
            .permissions
            .pending
            .as_ref()
            .is_some_and(|p| p.id == id)
        {
            session.permissions.pending = None;
        }
        allowed
    }

    fn log(&self, line: String) {
        let app = self.0.state::<App>();
        let session = app.session();
        if let Some(vault) = &session.vault {
            let _ = vault.add_log(&line);
        }
    }

    fn turn_off(&self) {
        let app = self.0.state::<App>();
        turn_everything_off(&mut app.session(), "An AI tool or the command line");
    }
}

pub(crate) fn start(handle: AppHandle) {
    let mut config = Config::default();
    #[allow(unused_mut)]
    let mut name = kluisje_broker::pipe::default_name();
    // Test hooks, not available in release builds.
    #[cfg(debug_assertions)]
    {
        config.allow_local_http = std::env::var_os("KLUISJE_ALLOW_LOCAL_HTTP").is_some();
        if let Ok(test) = std::env::var("KLUISJE_PIPE") {
            name = test;
        }
    }
    config.allow_local_http &= cfg!(debug_assertions);
    let host = BrokerHost(handle);
    let served = kluisje_broker::pipe::serve(&name, move |request| {
        kluisje_broker::handle(&host, config, request)
    });
    if let Err(error) = served {
        eprintln!("AI connection not started: {error}");
    }
}

#[derive(Serialize)]
pub(crate) struct AiState {
    enabled: bool,
    commands: bool,
    log: Vec<(u64, String)>,
}

#[tauri::command]
pub(crate) fn ai_state(app: State<App>) -> Reply<AiState> {
    app.with_vault(|v| {
        Ok(AiState {
            enabled: setting_on(v, "ai"),
            commands: setting_on(v, "commands"),
            log: v.log()?,
        })
    })
}

/// Switching something on needs fresh proof; switching off never does.
#[tauri::command]
pub(crate) fn set_ai(app: State<App>, enabled: bool, commands: bool) -> Reply<()> {
    let mut session = app.session();
    if !enabled {
        turn_everything_off(&mut session, "You");
        return Ok(());
    }
    let vault = session.vault.as_ref().ok_or("Your safe is locked.")?;
    let raises = !setting_on(vault, "ai") || (commands && !setting_on(vault, "commands"));
    if raises && !session.permissions.take_proof() {
        return Err("Please confirm it is you first.".into());
    }
    let vault = session.vault.as_ref().ok_or("Your safe is locked.")?;
    let on = |b: bool| if b { "on" } else { "off" };
    vault.set_setting("ai", "on").map_err(text)?;
    vault.set_setting("commands", on(commands)).map_err(text)?;
    vault
        .add_log(&format!(
            "You turned AI access on (commands {}).",
            on(commands)
        ))
        .map_err(text)
}

#[derive(Serialize)]
pub(crate) struct Question {
    id: u64,
    #[serde(flatten)]
    ask: Ask,
}

#[tauri::command]
pub(crate) fn pending(app: State<App>) -> Option<Question> {
    let session = app.session();
    session.permissions.pending.as_ref().map(|p| Question {
        id: p.id,
        ask: p.ask.clone(),
    })
}

#[tauri::command]
pub(crate) fn answer(app: State<App>, id: u64, choice: String) -> Reply<()> {
    let mut session = app.session();
    let permissions = &mut session.permissions;
    let Some(pending) = permissions.pending.as_ref().filter(|p| p.id == id) else {
        return Err("That question is no longer open.".into());
    };
    let ask = pending.ask.clone();
    let allow = matches!(choice.as_str(), "once" | "hour");
    // A program that can move the mouse must not be able to allow risky things.
    if allow && (ask.is_command || choice == "hour") && !permissions.take_proof() {
        return Err("Please confirm it is you first.".into());
    }
    if choice == "hour" && !ask.is_command {
        for key in &ask.keys {
            permissions
                .hour
                .push((key.clone(), ask.host.clone(), Instant::now()));
        }
    }
    if !allow {
        permissions
            .refused
            .push((ask.keys.clone(), ask.host.clone(), Instant::now()));
    }
    if let Some(pending) = permissions.pending.take() {
        let _ = pending.reply.send(allow);
    }
    Ok(())
}

/// A deliberate "yes" on screen, before AI gets more reach. There is no sentence
/// to check, so this only guards against accidents.
#[tauri::command]
pub(crate) fn prove(app: State<App>) {
    app.session().permissions.proved_at = Some(Instant::now());
}
