//! Finds secret keys left in project files, and can swap them for a placeholder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::detect::detect;
use crate::item::ItemKind;

const SKIP_DIRS: [&str; 8] = [
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    "venv",
    ".venv",
];
const EXTENSIONS: [&str; 8] = [
    "json",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "properties",
];
const MAX_FILE: u64 = 1024 * 1024;
const MAX_FILES: usize = 20_000;
const MAX_FINDINGS: usize = 200;
const MAX_DEPTH: usize = 8;

pub struct Finding {
    pub path: PathBuf,
    /// Counted from 1.
    pub line: usize,
    pub name: String,
    pub value: Zeroizing<String>,
    pub domain: &'static str,
}

fn is_config(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    name.starts_with(".env")
        || name == ".npmrc"
        || name.ends_with(".env")
        || path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Values that are obviously examples or already point somewhere else.
fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "{{", "${", "<", "xxxx", "your", "changeme", "example", "...",
    ]
    .iter()
    .any(|p| lower.contains(p))
}

fn in_line(line: &str) -> Option<(String, &str, &'static str)> {
    let line = line.trim();
    if line.starts_with('#') || line.starts_with("//") {
        return None;
    }
    let (left, right) = line.split_once(['=', ':']).unwrap_or(("", line));
    let variable = left
        .trim()
        .trim_start_matches("export ")
        .trim_matches(['"', '\'']);

    // A value that looks like a known key, anywhere on the line.
    let tokens = line.split(|c: char| c.is_whitespace() || "\"'=:,;()[]{}".contains(c));
    for token in tokens {
        if let Some(found) = detect(token) {
            if found.kind == ItemKind::SecretKey && !is_placeholder(token) {
                let name = if variable.is_empty() {
                    found.name
                } else {
                    variable
                };
                return Some((name.to_string(), token, found.domain));
            }
        }
    }

    // Or a variable whose name says it is secret.
    let upper = variable.to_ascii_uppercase();
    let secret_name = ["KEY", "SECRET", "TOKEN", "PASSWORD", "PASSWD"]
        .iter()
        .any(|w| upper.contains(w));
    let value = right.trim().trim_end_matches(',').trim_matches(['"', '\'']);
    let plausible = value.len() >= 8 && !value.contains(char::is_whitespace);
    (secret_name && plausible && !is_placeholder(value)).then(|| (variable.to_string(), value, ""))
}

fn scan_file(path: &Path, out: &mut Vec<Finding>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let text = Zeroizing::new(text);
    for (number, line) in text.lines().enumerate() {
        if out.len() >= MAX_FINDINGS {
            return;
        }
        if let Some((name, value, domain)) = in_line(line) {
            out.push(Finding {
                path: path.to_path_buf(),
                line: number + 1,
                name,
                value: Zeroizing::new(value.to_string()),
                domain,
            });
        }
    }
}

/// Links are not followed, so the scan stays inside the chosen folder.
pub fn scan(folder: &Path) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut todo = vec![(folder.to_path_buf(), 0)];
    let mut files = 0;
    while let Some((dir, depth)) = todo.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                let name = entry.file_name();
                let skip = name.to_str().is_some_and(|n| SKIP_DIRS.contains(&n));
                if !skip && depth < MAX_DEPTH {
                    todo.push((path, depth + 1));
                }
            } else if kind.is_file()
                && files < MAX_FILES
                && is_config(&path)
                && entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE)
            {
                files += 1;
                scan_file(&path, &mut out);
            }
        }
    }
    out
}

/// Replaces the value on that one line. Fails if the file changed since the scan.
pub fn replace_in_file(finding: &Finding, placeholder: &str) -> io::Result<()> {
    let text = Zeroizing::new(fs::read_to_string(&finding.path)?);
    let mut changed = false;
    let new: String = text
        .split_inclusive('\n')
        .enumerate()
        .map(|(i, line)| {
            if i + 1 == finding.line && line.contains(finding.value.as_str()) {
                changed = true;
                line.replacen(finding.value.as_str(), placeholder, 1)
            } else {
                line.to_string()
            }
        })
        .collect();
    if !changed {
        return Err(io::Error::new(io::ErrorKind::NotFound, "file changed"));
    }
    // Write next to it first, so a crash cannot leave half a file.
    let mut temporary = finding.path.clone().into_os_string();
    temporary.push(".kluisje-new");
    fs::write(&temporary, new)?;
    fs::rename(&temporary, &finding.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_replaces_only_real_looking_keys() {
        let dir = tempfile::tempdir().unwrap();
        let env = dir.path().join(".env");
        fs::write(
            &env,
            "# comment\nOPENAI_API_KEY=sk-FAKE000000000000000000\r\nAPI_KEY=your-key-here\nPORT=3000\nDB_PASSWORD=\"fake-db-pass\"\n",
        )
        .unwrap();
        fs::create_dir(dir.path().join("node_modules")).unwrap();
        fs::write(dir.path().join("node_modules/.env"), "TOKEN=abcdefgh1234\n").unwrap();

        let found = scan(dir.path());
        let names: Vec<_> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["OPENAI_API_KEY", "DB_PASSWORD"]);

        replace_in_file(&found[0], "{{kluisje:OPENAI_API_KEY}}").unwrap();
        let text = fs::read_to_string(&env).unwrap();
        assert!(text.contains("OPENAI_API_KEY={{kluisje:OPENAI_API_KEY}}\r\n"));
        assert!(text.contains("PORT=3000"));
        assert!(replace_in_file(&found[0], "x").is_err());
    }
}
