use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::scrub::scrub_and_cap;
use crate::{find, tidy, Ask, Host, Response};

const TIME_LIMIT: Duration = Duration::from_secs(60);
const MAX_OUTPUT: u64 = 1024 * 1024;

/// Reads in the background so a chatty program cannot stall on a full pipe.
fn collect(mut from: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut out = Vec::new();
        let _ = from.by_ref().take(MAX_OUTPUT).read_to_end(&mut out);
        let _ = std::io::copy(&mut from, &mut std::io::sink());
        let _ = send.send(out);
    });
    receive
}

pub(crate) fn run(
    host: &dyn Host,
    client: &str,
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    secret_env: &BTreeMap<String, String>,
) -> Result<Response, String> {
    let client = tidy(client);
    let keys = host.keys()?;
    if !host.commands_enabled() {
        return Err("Running commands is switched off in Keyvault.".into());
    }
    if secret_env.is_empty() {
        return Err("Name at least one secret. Commands without a secret are not run.".into());
    }
    for (variable, name) in secret_env {
        let valid = !variable.is_empty()
            && variable
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err(format!("\"{variable}\" is not a valid variable name."));
        }
        find(&keys, name)?;
    }
    drop(keys);

    let mut what = std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .map(|part| format!("{part:?}"))
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(dir) = cwd {
        what.push_str(&format!("\nin folder {dir}"));
    }
    let ask = Ask {
        client: client.clone(),
        keys: secret_env.values().cloned().collect(),
        host: String::new(),
        what,
        is_command: true,
    };
    if !host.approve(&ask) {
        host.log(format!("Not allowed: {client} asked to run a command."));
        return Err("The user did not allow this.".into());
    }

    let keys = host.keys()?;
    if !host.commands_enabled() {
        return Err("Running commands is switched off in Keyvault.".into());
    }
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    let mut secrets = Vec::new();
    for (variable, name) in secret_env {
        let secret = find(&keys, name)?.secret.as_str();
        command.env(variable, secret);
        secrets.push(secret);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    host.log(format!(
        "{client} ran {program} with {}.",
        ask.keys.join(", ")
    ));
    let mut child = command
        .spawn()
        .map_err(|_| format!("\"{program}\" could not be started."))?;
    let stdout = child.stdout.take().map(collect);
    let stderr = child.stderr.take().map(collect);

    let started = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if started.elapsed() < TIME_LIMIT => thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    // A leftover grandchild can keep the output open, so do not wait forever.
    let text = |receiver: Option<mpsc::Receiver<Vec<u8>>>| {
        let bytes = receiver
            .and_then(|r| r.recv_timeout(Duration::from_secs(2)).ok())
            .unwrap_or_default();
        scrub_and_cap(&bytes, &secrets)
    };
    Ok(Response::Run {
        code,
        stdout: text(stdout),
        stderr: text(stderr),
    })
}
