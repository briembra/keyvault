//! Adds Keyvault as an MCP server to the AI tools on this computer.
//!
//! This only makes Keyvault known to a tool. AI access stays off until the user
//! turns it on, and every use of a key is still asked.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Manager};
use toml_edit::{value, Array, DocumentMut, Item, Table};

use crate::{text, Reply};

const NAME: &str = "kluisje";
/// Present when the user pressed "Disconnect": do not add ourselves again.
const OPT_OUT: &str = "no-auto-connect";

/// Written into a tool's personal instructions, between two markers, so the rest
/// of the file stays yours. Removed again when you switch the tool off.
const RULE_START: &str = "<!-- keyvault:start -->";
const RULE_END: &str = "<!-- keyvault:end -->";
const RULE: &str = "## Secrets: always use Keyvault
- API keys and tokens: never ask me to paste one in the chat, and never write one into code, \
.env files or commands. Use the `kluisje` MCP server: `list_secrets`, then `http_request` with \
`{{kluisje:NAME}}` in a header.
- If a key you need is not there, ask me to add it in Keyvault.
- Card numbers and sign-in passwords: never ask for them or type them. Keyvault does not share \
them with AI. Ask me to copy them from Keyvault and enter them myself.";

struct Tool {
    name: &'static str,
    config: PathBuf,
    /// The file with instructions this tool reads in every project.
    rules: Option<PathBuf>,
}

/// The settings files of the AI tools that are installed.
fn tools(home: &Path, roaming: &Path, local: &Path) -> Vec<Tool> {
    let mut found = Vec::new();
    let mut add = |name, installed: bool, config, rules| {
        if installed {
            found.push(Tool {
                name,
                config,
                rules,
            });
        }
    };
    let code = home.join(".claude.json");
    add(
        "Claude Code",
        code.is_file() || home.join(".claude").is_dir(),
        code,
        Some(home.join(".claude/CLAUDE.md")),
    );

    let desktop = "claude_desktop_config.json";
    let plain = roaming.join("Claude");
    add("Claude Desktop", plain.is_dir(), plain.join(desktop), None);
    // The Microsoft Store version keeps its settings inside its own package.
    for entry in fs::read_dir(local.join("Packages"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry.file_name().to_string_lossy().starts_with("Claude_") {
            let dir = entry.path().join("LocalCache/Roaming/Claude");
            add(
                "Claude Desktop (Store)",
                dir.is_dir(),
                dir.join(desktop),
                None,
            );
        }
    }

    let cursor = home.join(".cursor");
    add("Cursor", cursor.is_dir(), cursor.join("mcp.json"), None);

    let codex = home.join(".codex");
    add(
        "Codex",
        codex.is_dir(),
        codex.join("config.toml"),
        Some(codex.join("AGENTS.md")),
    );

    // Newer versions keep one shared file; older ones their own.
    let gemini = home.join(".gemini");
    let shared = gemini.join("config/mcp_config.json");
    let own = gemini.join("antigravity/mcp_config.json");
    add(
        "Antigravity",
        gemini.join("antigravity").is_dir(),
        if shared.is_file() { shared } else { own },
        Some(gemini.join("GEMINI.md")),
    );
    found
}

fn installed() -> Vec<Tool> {
    let dir = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_default());
    tools(&dir("USERPROFILE"), &dir("APPDATA"), &dir("LOCALAPPDATA"))
}

fn read(config: &Path) -> Reply<Map<String, Value>> {
    let content = match fs::read_to_string(config) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(text(e)),
    };
    let content = content.trim_start_matches('\u{feff}').trim();
    if content.is_empty() {
        return Ok(Map::new());
    }
    // Never rewrite a file we do not fully understand.
    serde_json::from_str(content).map_err(|_| "Its settings file could not be read.".into())
}

/// Keeps a copy of the old file and swaps the new one in as a whole.
fn write(config: &Path, settings: &Map<String, Value>) -> Reply<()> {
    save(
        config,
        &serde_json::to_string_pretty(settings).map_err(text)?,
    )
}

/// Keeps a copy of what was there and never leaves a half written file.
fn save(config: &Path, content: &str) -> Reply<()> {
    let with = |ending: &str| {
        let mut name = config.as_os_str().to_owned();
        name.push(ending);
        PathBuf::from(name)
    };
    if config.is_file() {
        fs::copy(config, with(".kluisje-backup")).map_err(text)?;
    }
    let temporary = with(".kluisje-new");
    fs::write(&temporary, content).map_err(text)?;
    fs::rename(&temporary, config).map_err(text)
}

/// Is an entry one that we made?
fn ours(entry: &Value) -> bool {
    let command = entry["command"].as_str().unwrap_or("");
    Path::new(command)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().starts_with(NAME))
}

fn is_toml(config: &Path) -> bool {
    config.extension().is_some_and(|e| e == "toml")
}

/// Codex keeps TOML. Comments and order stay as they were.
fn read_toml(config: &Path) -> Reply<DocumentMut> {
    let content = match fs::read_to_string(config) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(text(e)),
    };
    content
        .trim_start_matches('\u{feff}')
        .parse()
        .map_err(|_| "Its settings file could not be read.".into())
}

fn toml_command(document: &DocumentMut) -> Option<&str> {
    document
        .get("mcp_servers")?
        .get(NAME)?
        .get("command")?
        .as_str()
}

fn named_like_us(command: &str) -> bool {
    Path::new(command)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().starts_with(NAME))
}

fn add_to_toml(config: &Path, exe: &str) -> Reply<()> {
    let mut document = read_toml(config)?;
    match toml_command(&document) {
        Some(current) if current == exe => return Ok(()),
        Some(current) if !named_like_us(current) => {
            return Err("Another program already uses the name \"kluisje\".".into())
        }
        _ => {}
    }
    let servers = document
        .entry("mcp_servers")
        .or_insert_with(|| {
            let mut table = Table::new();
            table.set_implicit(true);
            Item::Table(table)
        })
        .as_table_mut()
        .ok_or("Its settings file has an unexpected shape.")?;
    let mut entry = Table::new();
    entry["command"] = value(exe);
    entry["args"] = value(Array::from_iter(["mcp"]));
    // Longer than the two minutes you get to answer the question.
    entry["tool_timeout_sec"] = value(180);
    servers.insert(NAME, Item::Table(entry));
    save(config, &document.to_string())
}

fn is_connected(config: &Path) -> bool {
    if is_toml(config) {
        return read_toml(config).is_ok_and(|d| toml_command(&d).is_some_and(named_like_us));
    }
    read(config).is_ok_and(|s| s.get("mcpServers").is_some_and(|m| ours(&m[NAME])))
}

/// Does nothing when already right, so settings files are rarely touched.
fn add_to(config: &Path, exe: &str) -> Reply<()> {
    if is_toml(config) {
        return add_to_toml(config, exe);
    }
    let mut settings = read(config)?;
    let servers = settings
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("Its settings file has an unexpected shape.")?;
    let wanted = json!({ "type": "stdio", "command": exe, "args": ["mcp"] });
    match servers.get(NAME) {
        Some(current) if *current == wanted => return Ok(()),
        Some(current) if !ours(current) => {
            return Err("Another program already uses the name \"kluisje\".".into())
        }
        _ => {}
    }
    servers.insert(NAME.into(), wanted);
    write(config, &settings)
}

fn remove_from(config: &Path) -> Reply<()> {
    if !is_connected(config) {
        return Ok(());
    }
    if is_toml(config) {
        let mut document = read_toml(config)?;
        if let Some(servers) = document
            .get_mut("mcp_servers")
            .and_then(Item::as_table_like_mut)
        {
            servers.remove(NAME);
        }
        return save(config, &document.to_string());
    }
    let mut settings = read(config)?;
    if let Some(servers) = settings
        .get_mut("mcpServers")
        .and_then(Value::as_object_mut)
    {
        servers.remove(NAME);
    }
    write(config, &settings)
}

/// The file without our block, and where the block was.
fn without_rule(content: &str) -> Option<(String, String)> {
    let start = content.find(RULE_START)?;
    let end = start + content[start..].find(RULE_END)? + RULE_END.len();
    let rest = content[end..].trim_start_matches(['\r', '\n']);
    Some((content[..start].to_string(), rest.to_string()))
}

/// Puts the block in the file (`on`) or takes it out again.
fn set_rule(file: &Path, on: bool) -> Reply<()> {
    let content = match fs::read_to_string(file) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(text(e)),
    };
    let block = format!("{RULE_START}\n{RULE}\n{RULE_END}\n");
    let new = match (without_rule(&content), on) {
        (Some((before, after)), true) => format!("{before}{block}{after}"),
        (Some((before, after)), false) => {
            format!("{}{after}", before.trim_end_matches('\n'))
                + if after.is_empty() && !before.trim().is_empty() {
                    "\n"
                } else {
                    ""
                }
        }
        (None, true) if content.is_empty() => block,
        (None, true) => format!("{}\n\n{block}", content.trim_end()),
        (None, false) => return Ok(()),
    };
    if new == content {
        return Ok(());
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(text)?;
    }
    save(file, &new)
}

impl Tool {
    fn set(&self, connected: bool, exe: &str) -> Reply<()> {
        if connected {
            add_to(&self.config, exe)?;
        } else {
            remove_from(&self.config)?;
        }
        match &self.rules {
            Some(file) => set_rule(file, connected),
            None => Ok(()),
        }
    }
}

fn this_exe() -> Reply<String> {
    Ok(std::env::current_exe().map_err(text)?.display().to_string())
}

fn opt_out_file(handle: &AppHandle) -> Reply<PathBuf> {
    let dir = handle.path().app_local_data_dir().map_err(text)?;
    fs::create_dir_all(&dir).map_err(text)?;
    Ok(dir.join(OPT_OUT))
}

/// Runs at every start, so a moved exe or a newly installed tool is picked up.
/// Tools you switched off, one name per line. An empty file means all of them.
fn switched_off(content: Option<&str>, all: &[&'static str]) -> Vec<&'static str> {
    let Some(content) = content else {
        return Vec::new();
    };
    if content.trim().is_empty() {
        return all.to_vec();
    }
    all.iter()
        .copied()
        .filter(|name| content.lines().any(|line| line == *name))
        .collect()
}

pub(crate) fn automatic(handle: &AppHandle) {
    if cfg!(debug_assertions) && std::env::var_os("KLUISJE_TEST_CONNECT").is_none() {
        return;
    }
    let Ok(file) = opt_out_file(handle) else {
        return;
    };
    let content = fs::read_to_string(file).ok();
    let tools = installed();
    let names: Vec<_> = tools.iter().map(|t| t.name).collect();
    let off = switched_off(content.as_deref(), &names);
    if let Ok(exe) = this_exe() {
        for tool in tools.iter().filter(|t| !off.contains(&t.name)) {
            let _ = tool.set(true, &exe);
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Connection {
    name: &'static str,
    connected: bool,
}

#[tauri::command]
pub(crate) fn connections() -> Vec<Connection> {
    installed()
        .into_iter()
        .map(|tool| Connection {
            name: tool.name,
            connected: is_connected(&tool.config),
        })
        .collect()
}

#[tauri::command]
pub(crate) fn set_connected(handle: AppHandle, connected: bool, name: Option<String>) -> Reply<()> {
    let file = opt_out_file(&handle)?;
    let tools = installed();
    let names: Vec<_> = tools.iter().map(|t| t.name).collect();
    let chosen = |tool: &str| name.as_deref().is_none_or(|n| n == tool);
    let mut off = switched_off(fs::read_to_string(&file).ok().as_deref(), &names);
    off.retain(|tool| !chosen(tool));
    if !connected {
        off.extend(names.iter().copied().filter(|tool| chosen(tool)));
    }
    if off.is_empty() {
        let _ = fs::remove_file(file);
    } else {
        fs::write(file, off.join("\n")).map_err(text)?;
    }
    let exe = this_exe()?;
    let mut problems = Vec::new();
    for tool in tools.iter().filter(|t| chosen(t.name)) {
        if let Err(problem) = tool.set(connected, &exe) {
            problems.push(format!("{}: {problem}", tool.name));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\fake\Kluisje.exe";

    #[test]
    fn adds_and_removes_without_touching_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".claude.json");
        let before = r#"{"zeta":1,"mcpServers":{"other":{"command":"x"}},"alpha":2}"#;
        fs::write(&config, before).unwrap();

        add_to(&config, EXE).unwrap();
        assert!(is_connected(&config));
        let after = fs::read_to_string(&config).unwrap();
        assert!(after.find("zeta") < after.find("alpha"), "order changed");
        assert!(after.contains("\"other\""));
        let backup = dir.path().join(".claude.json.kluisje-backup");
        assert_eq!(fs::read_to_string(&backup).unwrap(), before);

        remove_from(&config).unwrap();
        assert!(!is_connected(&config));
        assert!(fs::read_to_string(&config).unwrap().contains("\"other\""));
    }

    #[test]
    fn leaves_unreadable_or_foreign_entries_alone() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("mcp.json");
        for content in [
            "{ not json",
            r#"{"mcpServers":{"kluisje":{"command":"someone-else.exe"}}}"#,
        ] {
            fs::write(&config, content).unwrap();
            assert!(add_to(&config, EXE).is_err());
            remove_from(&config).unwrap();
            assert_eq!(fs::read_to_string(&config).unwrap(), content);
        }
    }

    #[test]
    fn only_installed_tools_are_touched() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(tools(root, root, root).is_empty());
        fs::create_dir(root.join(".cursor")).unwrap();
        fs::create_dir_all(root.join("Packages/Claude_abc/LocalCache/Roaming/Claude")).unwrap();
        let names: Vec<_> = tools(root, root, root).iter().map(|t| t.name).collect();
        assert_eq!(names, ["Claude Desktop (Store)", "Cursor"]);
    }

    #[test]
    fn codex_settings_keep_their_comments() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.toml");
        let before = "# mine\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"x\"\n";
        fs::write(&config, before).unwrap();
        add_to(&config, EXE).unwrap();
        assert!(is_connected(&config));
        let after = fs::read_to_string(&config).unwrap();
        assert!(after.starts_with(before), "{after}");
        remove_from(&config).unwrap();
        assert!(!is_connected(&config));
        assert_eq!(fs::read_to_string(&config).unwrap(), before);
    }

    #[test]
    fn the_rule_leaves_your_own_instructions_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("CLAUDE.md");
        let mine = "# Mine\n\nBe brief.\n";
        fs::write(&file, mine).unwrap();
        set_rule(&file, true).unwrap();
        set_rule(&file, true).unwrap();
        let with = fs::read_to_string(&file).unwrap();
        assert!(with.starts_with(mine));
        assert_eq!(with.matches(RULE_START).count(), 1);
        set_rule(&file, false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), mine);
    }

    #[test]
    fn remembers_which_tools_you_switched_off() {
        let all = ["Cursor", "Codex"];
        assert!(switched_off(None, &all).is_empty());
        assert_eq!(switched_off(Some(""), &all), all);
        assert_eq!(switched_off(Some("Codex"), &all), ["Codex"]);
    }
}
