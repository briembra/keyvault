//! Import, recognising pasted values, the leak scanner, the check-up and codes.

use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kluisje_core::{detect, health, import_csv, scan, totp, Detected, Item, ItemKind};
use serde::Serialize;
use sha1::{Digest, Sha1};
use tauri::State;
use zeroize::Zeroizing;

use crate::{from_hex, text, to_hex, App, Reply};

/// Held in the app, never sent to the window.
#[derive(Default)]
pub(crate) struct Easy {
    imported: Option<PathBuf>,
    findings: Vec<scan::Finding>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// File windows cannot be clicked by the tests, so debug builds accept a path
/// from an environment variable instead. Not available in release builds.
fn test_choice(variable: &str) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os(variable).map(PathBuf::from)
    } else {
        None
    }
}

#[tauri::command]
pub(crate) fn recognise(value: String) -> Option<Detected> {
    detect(&Zeroizing::new(value))
}

#[tauri::command]
pub(crate) fn code(app: State<App>, id: String) -> Reply<(String, u64)> {
    let id = from_hex(&id)?;
    let setup = app.with_vault(|v| Ok(Zeroizing::new(v.get(&id)?.totp.clone())))?;
    totp(&setup, now()).map_err(text)
}

#[derive(Serialize)]
pub(crate) struct Imported {
    added: usize,
    skipped: usize,
}

/// Returns nothing when the user closed the file window.
#[tauri::command(async)]
pub(crate) fn import(app: State<App>) -> Reply<Option<Imported>> {
    let Some(path) = test_choice("KLUISJE_TEST_CSV").or_else(|| {
        rfd::FileDialog::new()
            .set_title("Choose the exported CSV file")
            .add_filter("CSV", &["csv"])
            .pick_file()
    }) else {
        return Ok(None);
    };
    let content = Zeroizing::new(
        std::fs::read_to_string(&path).map_err(|_| "That file could not be read.".to_string())?,
    );
    let items = import_csv(&content).map_err(text)?;
    let total = items.len();
    let added = app.with_vault(|v| {
        let mut known = v.list()?;
        let mut added = 0;
        for item in items {
            let double = known.iter().any(|(_, k)| {
                k.name == item.name && k.username == item.username && k.secret == item.secret
            });
            if !double {
                let id = v.add(item.clone())?;
                known.push((id, item));
                added += 1;
            }
        }
        Ok(added)
    })?;
    app.session().easy.imported = Some(path);
    Ok(Some(Imported {
        added,
        skipped: total - added,
    }))
}

/// Deletes only the file that was just imported.
#[tauri::command]
pub(crate) fn delete_imported(app: State<App>) -> Reply<()> {
    let path = app.session().easy.imported.take();
    let path = path.ok_or("There is no imported file to delete.")?;
    std::fs::remove_file(path).map_err(|_| "The file could not be deleted.".into())
}

#[derive(Serialize)]
pub(crate) struct Found {
    file: String,
    line: usize,
    name: String,
    /// The first characters only.
    hint: String,
}

#[tauri::command(async)]
pub(crate) fn scan_folder(app: State<App>) -> Reply<Option<Vec<Found>>> {
    app.with_vault(|_| Ok(()))?;
    let Some(folder) = test_choice("KLUISJE_TEST_FOLDER").or_else(|| {
        rfd::FileDialog::new()
            .set_title("Choose a folder to check for keys")
            .pick_folder()
    }) else {
        return Ok(None);
    };
    let findings = scan::scan(&folder);
    let shown = findings
        .iter()
        .map(|f| Found {
            file: f.path.display().to_string(),
            line: f.line,
            name: f.name.clone(),
            hint: f.value.chars().take(4).chain("…".chars()).collect(),
        })
        .collect();
    let mut session = app.session();
    if session.vault.is_none() {
        return Err("Your safe is locked.".into());
    }
    session.easy.findings = findings;
    Ok(Some(shown))
}

#[derive(Serialize)]
pub(crate) struct Saved {
    saved: usize,
    replaced: usize,
}

/// Puts the chosen findings in the safe; optionally takes them out of the files.
#[tauri::command]
pub(crate) fn save_found(app: State<App>, chosen: Vec<usize>, replace: bool) -> Reply<Saved> {
    let findings = std::mem::take(&mut app.session().easy.findings);
    let (mut saved, mut replaced) = (0, 0);
    for index in chosen {
        let Some(finding) = findings.get(index) else {
            continue;
        };
        // One name per value, so a placeholder can only mean one secret.
        let name = app.with_vault(|v| {
            let items = v.list()?;
            let mut name = finding.name.replace(['{', '}'], "");
            let mut number = 2;
            loop {
                match items.iter().find(|(_, i)| i.name == name) {
                    Some((_, i)) if i.secret == finding.value.as_str() => return Ok(name),
                    Some(_) => {
                        name = format!("{} {number}", finding.name);
                        number += 1;
                    }
                    None => {
                        let mut item =
                            Item::new(ItemKind::SecretKey, name.clone(), finding.value.as_str());
                        item.notes = format!("Found in {}", finding.path.display());
                        item.url = finding.domain.to_string();
                        v.add(item)?;
                        return Ok(name);
                    }
                }
            }
        })?;
        saved += 1;
        if replace && scan::replace_in_file(finding, &format!("{{{{kluisje:{name}}}}}")).is_ok() {
            replaced += 1;
        }
    }
    Ok(Saved { saved, replaced })
}

#[derive(Serialize)]
pub(crate) struct Advice {
    id: String,
    name: String,
    message: &'static str,
}

#[tauri::command]
pub(crate) fn health_check(app: State<App>) -> Reply<Vec<Advice>> {
    app.with_vault(|v| {
        Ok(health::check(&v.list()?, now())
            .into_iter()
            .map(|p| Advice {
                id: to_hex(&p.id),
                name: p.name,
                message: p.message,
            })
            .collect())
    })
}

/// Asks Have I Been Pwned which passwords appear in known leaks. Only the first
/// five characters of a hash leave this computer. Runs only when the user asks.
#[tauri::command(async)]
pub(crate) fn leak_check(app: State<App>) -> Reply<Vec<String>> {
    let hashes: Vec<(String, String)> = app.with_vault(|v| {
        Ok(v.list()?
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Password)
            .map(|(_, i)| {
                let hash = data_encoding::HEXUPPER.encode(&Sha1::digest(i.secret.as_bytes()));
                (i.name.clone(), hash)
            })
            .collect())
    })?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .https_only(true)
        .build()
        .into();
    let offline = || "The check could not reach the internet. Try again later.".to_string();
    let mut leaked = Vec::new();
    for (name, hash) in hashes {
        let (start, rest) = hash.split_at(5);
        let mut list = String::new();
        agent
            .get(format!("https://api.pwnedpasswords.com/range/{start}"))
            .header("Add-Padding", "true")
            .call()
            .map_err(|_| offline())?
            .body_mut()
            .as_reader()
            .take(1024 * 1024)
            .read_to_string(&mut list)
            .map_err(|_| offline())?;
        // Padding lines have a count of zero.
        let found = list.lines().any(|line| {
            line.split_once(':')
                .is_some_and(|(suffix, count)| suffix == rest && count.trim() != "0")
        });
        if found {
            leaked.push(name);
        }
    }
    Ok(leaked)
}
