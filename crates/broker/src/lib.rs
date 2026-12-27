//! Lets AI tools use secret keys without receiving them.
//!
//! The rules live here; the desktop app supplies the keys and asks the user.

mod http;
#[cfg(windows)]
pub mod mcp;
#[cfg(windows)]
pub mod pipe;
mod run;
mod scrub;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub use scrub::scrub;

/// Shorter values cannot be filtered from output without mangling it.
const MIN_SECRET_LEN: usize = 8;

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    ListSecrets,
    Http {
        client: String,
        method: String,
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default)]
        body: String,
    },
    Run {
        client: String,
        program: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
        /// Environment variable name to secret name.
        secret_env: BTreeMap<String, String>,
    },
    /// The emergency stop. Turning AI access off never needs approval.
    TurnOff,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Response {
    Secrets {
        secrets: Vec<SecretName>,
    },
    Http {
        status: u16,
        headers: Vec<(String, String)>,
        body: String,
    },
    Run {
        code: Option<i32>,
        stdout: String,
        stderr: String,
    },
    Done,
    Error {
        message: String,
    },
}

#[derive(Serialize, Deserialize, Debug)]
pub struct SecretName {
    pub name: String,
    pub allowed_domains: Vec<String>,
}

/// A key the user has opened up to AI tools.
pub struct Key {
    pub name: String,
    pub domains: Vec<String>,
    pub secret: Zeroizing<String>,
}

/// What the user is asked to allow. Never contains a secret.
#[derive(Clone, Serialize)]
pub struct Ask {
    /// The name the tool gave itself. It is not verified.
    pub client: String,
    pub keys: Vec<String>,
    /// Website for a request; empty for a command.
    pub host: String,
    /// "GET https://..." or the full command line.
    pub what: String,
    pub is_command: bool,
}

pub trait Host: Send + Sync {
    /// The keys AI may use right now. Fails when locked or AI access is off.
    fn keys(&self) -> Result<Vec<Key>, String>;
    fn commands_enabled(&self) -> bool;
    /// Blocks until the user answers.
    fn approve(&self, ask: &Ask) -> bool;
    fn log(&self, line: String);
    fn turn_off(&self);
}

#[derive(Clone, Copy, Default)]
pub struct Config {
    /// Only for tests against a server on this computer.
    pub allow_local_http: bool,
}

pub fn handle(host: &dyn Host, config: Config, request: Request) -> Response {
    let result = match request {
        Request::ListSecrets => host.keys().map(|keys| Response::Secrets {
            secrets: keys
                .into_iter()
                .map(|k| SecretName {
                    name: k.name,
                    allowed_domains: k.domains,
                })
                .collect(),
        }),
        Request::Http {
            client,
            method,
            url,
            headers,
            body,
        } => http::send(host, config, &client, &method, &url, &headers, &body),
        Request::Run {
            client,
            program,
            args,
            cwd,
            secret_env,
        } => run::run(host, &client, &program, &args, cwd.as_deref(), &secret_env),
        Request::TurnOff => {
            host.turn_off();
            Ok(Response::Done)
        }
    };
    result.unwrap_or_else(|message| Response::Error { message })
}

fn find<'a>(keys: &'a [Key], name: &str) -> Result<&'a Key, String> {
    let mut matches = keys.iter().filter(|k| k.name == name);
    let key = matches
        .next()
        .ok_or_else(|| format!("There is no secret named \"{name}\" that AI tools may use."))?;
    if matches.next().is_some() {
        return Err(format!(
            "More than one secret is named \"{name}\". Ask the user to rename one."
        ));
    }
    if key.secret.len() < MIN_SECRET_LEN {
        return Err(format!("\"{name}\" is too short to be used safely."));
    }
    Ok(key)
}

/// Self-reported text shown to the user: keep it short and on one line.
fn tidy(client: &str) -> String {
    let clean: String = client
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    if clean.trim().is_empty() {
        "An AI tool".into()
    } else {
        clean
    }
}

/// Turns "https://Api.Example.com/v1" into "api.example.com".
pub fn normalize_domain(input: &str) -> Option<String> {
    let input = input.trim();
    let with_scheme = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let url = url::Url::parse(&with_scheme).ok()?;
    let host = url.host_str()?.to_string();
    let plain = url.username().is_empty() && !host.contains('*');
    (plain && (host.contains('.') || host == "localhost")).then_some(host)
}

/// The whole website behind an address: "platform.openai.com/keys" gives "openai.com".
/// Hosting names count as their own site, so "me.github.io" does not give "github.io".
pub fn site_of(input: &str) -> Option<String> {
    let host = normalize_domain(input)?;
    Some(psl::domain_str(&host).map_or(host.clone(), str::to_string))
}

/// May a key for `domain` travel to `host`? A whole website covers its own
/// subdomains. A more exact address covers only itself.
pub fn covers(domain: &str, host: &str) -> bool {
    host == domain
        || (psl::domain_str(domain) == Some(domain)
            && host
                .strip_suffix(domain)
                .is_some_and(|rest| rest.ends_with('.')))
}

#[cfg(test)]
mod tests;
