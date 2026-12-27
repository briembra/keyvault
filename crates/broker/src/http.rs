use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::time::Duration;

use zeroize::Zeroizing;

use crate::scrub::{scrub, scrub_and_cap};
use crate::{find, tidy, Ask, Config, Host, Key, Response};

const OPEN: &str = "{{kluisje:";
const CLOSE: &str = "}}";
const MAX_READ: u64 = 2 * 1024 * 1024;
const METHODS: [&str; 6] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];
/// These could send the key somewhere else or hide it from the output filter.
const BLOCKED_HEADERS: [&str; 6] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "accept-encoding",
    "te",
];

/// The secret names used in a header value.
fn placeholders(value: &str) -> Result<Vec<&str>, String> {
    let mut names = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find(OPEN) {
        rest = &rest[start + OPEN.len()..];
        let end = rest
            .find(CLOSE)
            .ok_or("A {{kluisje:NAME}} placeholder is not closed.")?;
        names.push(&rest[..end]);
        rest = &rest[end + CLOSE.len()..];
    }
    Ok(names)
}

/// Fills in the placeholders in one pass, so a secret is never searched again.
fn fill(value: &str, keys: &[Key]) -> Result<Zeroizing<String>, String> {
    let mut out = Zeroizing::new(String::new());
    let mut rest = value;
    while let Some(start) = rest.find(OPEN) {
        out.push_str(&rest[..start]);
        rest = &rest[start + OPEN.len()..];
        let end = rest.find(CLOSE).ok_or("Placeholder is not closed.")?;
        out.push_str(&find(keys, &rest[..end])?.secret);
        rest = &rest[end + CLOSE.len()..];
    }
    out.push_str(rest);
    Ok(out)
}

pub(crate) fn send(
    host: &dyn Host,
    config: Config,
    client: &str,
    method: &str,
    url: &str,
    headers: &BTreeMap<String, String>,
    body: &str,
) -> Result<Response, String> {
    let client = tidy(client);
    let keys = host.keys()?;

    let method = method.to_ascii_uppercase();
    if !METHODS.contains(&method.as_str()) {
        return Err("That request method is not supported.".into());
    }
    if url.contains(OPEN) || url.contains("%7B%7Bkluisje") || body.contains(OPEN) {
        return Err("Secrets may only be used in headers, not in the address or body.".into());
    }
    let parsed = url::Url::parse(url).map_err(|_| "That is not a valid web address.")?;
    let target = parsed.host_str().ok_or("The address has no website.")?;
    let local = config.allow_local_http && target == "127.0.0.1";
    if parsed.scheme() != "https" && !(parsed.scheme() == "http" && local) {
        return Err("Only https addresses are allowed.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("The address may not contain a user name or password.".into());
    }
    if !body.is_empty() && matches!(method.as_str(), "GET" | "HEAD") {
        return Err("This request method cannot have a body.".into());
    }

    let mut used = BTreeSet::new();
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if BLOCKED_HEADERS.contains(&lower.as_str()) || lower.starts_with("proxy-") {
            return Err(format!("The header \"{name}\" is not allowed."));
        }
        for secret in placeholders(value)? {
            let key = find(&keys, secret)?;
            if !key.domains.iter().any(|d| crate::covers(d, target)) {
                host.log(format!(
                    "Blocked: {client} tried to send \"{secret}\" to {target}."
                ));
                return Err(format!("\"{secret}\" may not be sent to {target}."));
            }
            used.insert(secret.to_string());
        }
    }
    if used.is_empty() {
        return Err(
            "Use {{kluisje:NAME}} in a header. Requests without a secret are not sent.".into(),
        );
    }
    drop(keys);

    let what = format!("{method} {parsed}");
    let ask = Ask {
        client: client.clone(),
        keys: used.iter().cloned().collect(),
        host: target.to_string(),
        what,
        is_command: false,
    };
    if !host.approve(&ask) {
        host.log(format!(
            "Not allowed: {client} asked to use a key for {target}."
        ));
        return Err("The user did not allow this.".into());
    }

    // Ask again: the safe may have been locked or AI switched off meanwhile.
    let keys = host.keys()?;
    let mut secrets = Vec::new();
    for name in &used {
        let key = find(&keys, name)?;
        if !key.domains.iter().any(|d| crate::covers(d, target)) {
            return Err(format!("\"{name}\" may not be sent to {target}."));
        }
        secrets.push(key.secret.as_str());
    }

    let mut request = ureq::http::Request::builder()
        .method(method.as_str())
        .uri(parsed.as_str());
    for (name, value) in headers {
        request = request.header(name, fill(value, &keys)?.as_str());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        // A redirect could lead the key to another website.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into();

    let failed = |e: String| format!("The request failed: {}", scrub(&e, &secrets));
    host.log(format!(
        "{client} used {} for {method} {target}.",
        ask.keys.join(", ")
    ));
    let mut response = if body.is_empty() {
        let request = request.body(()).map_err(|_| "A header is not valid.")?;
        agent.run(request)
    } else {
        let request = request
            .body(body.to_string())
            .map_err(|_| "A header is not valid.")?;
        agent.run(request)
    }
    .map_err(|e| failed(e.to_string()))?;

    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes());
            (name.to_string(), scrub(&value, &secrets))
        })
        .collect();
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_READ)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(e.to_string()))?;

    Ok(Response::Http {
        status,
        headers,
        body: scrub_and_cap(&bytes, &secrets),
    })
}
