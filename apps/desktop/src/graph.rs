//! What the canvas needs: remembered positions and wiring a key to websites.

use tauri::State;

use crate::{from_hex, text, App, Reply};

const LAYOUT_LIMIT: usize = 256 * 1024;

/// Card positions. Stored encrypted, because website names are in it.
#[tauri::command]
pub(crate) fn layout_get(app: State<App>) -> Reply<Option<String>> {
    app.with_vault(|v| v.setting("layout"))
}

#[tauri::command]
pub(crate) fn layout_save(app: State<App>, layout: String) -> Reply<()> {
    if layout.len() > LAYOUT_LIMIT {
        return Err("The canvas is too large to remember.".into());
    }
    app.with_vault(|v| v.set_setting("layout", &layout))
}

/// Sets which websites a key may be sent to. No websites means AI may not use it.
#[tauri::command]
pub(crate) fn set_reach(app: State<App>, id: String, domains: Vec<String>) -> Reply<()> {
    let id = from_hex(&id)?;
    let mut clean: Vec<String> = Vec::new();
    for entry in &domains {
        let mut domain = kluisje_broker::normalize_domain(entry)
            .ok_or_else(|| format!("\"{entry}\" is not a website address."))?;
        if !app
            .with_vault(|v| v.get(&id))?
            .allowed_domains
            .contains(&domain)
        {
            domain = kluisje_broker::site_of(entry).unwrap_or(domain);
        }
        if !clean.contains(&domain) {
            clean.push(domain);
        }
    }

    let mut item = app.with_vault(|v| v.get(&id))?;
    if item.kind != kluisje_core::ItemKind::SecretKey {
        return Err("Only secret keys can be wired to AI.".into());
    }
    let widens = !clean.is_empty()
        && (!item.ai_allowed || clean.iter().any(|d| !item.allowed_domains.contains(d)));
    // Same rule as the form: a program must not be able to click this open.
    if widens && !app.session().permissions.take_proof() {
        return Err("Please confirm it is you first.".into());
    }

    item.ai_allowed = !clean.is_empty();
    item.allowed_domains = clean;
    let line = if item.ai_allowed {
        format!(
            "You wired {} to {}.",
            item.name,
            item.allowed_domains.join(", ")
        )
    } else {
        format!("You disconnected {} from AI.", item.name)
    };
    app.with_vault(|v| {
        v.update(&id, item)?;
        v.add_log(&line)
    })
    .map_err(text)
}
