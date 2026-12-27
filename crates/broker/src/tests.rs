//! Fake keys and a server on this computer only.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Mutex;
use std::thread;

use zeroize::Zeroizing;

use super::*;

const FAKE: &str = "sk-test-FAKE-0123456789";

#[derive(Default)]
struct Fake {
    allow: bool,
    commands: bool,
    asked: Mutex<Vec<String>>,
    log: Mutex<Vec<String>>,
}

impl Host for Fake {
    fn keys(&self) -> Result<Vec<Key>, String> {
        Ok(vec![Key {
            name: "test key".into(),
            domains: vec!["127.0.0.1".into()],
            secret: Zeroizing::new(FAKE.into()),
        }])
    }
    fn commands_enabled(&self) -> bool {
        self.commands
    }
    fn approve(&self, ask: &Ask) -> bool {
        self.asked.lock().unwrap().push(ask.what.clone());
        self.allow
    }
    fn log(&self, line: String) {
        self.log.lock().unwrap().push(line);
    }
    fn turn_off(&self) {}
}

/// Answers once: echoes the request headers, or the given status line.
fn server(status: &'static str) -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut seen = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" || line.is_empty() {
                break;
            }
            seen.push_str(&line);
        }
        write!(
            stream,
            "HTTP/1.1 {status}\r\nX-Echo: {FAKE}\r\nLocation: http://127.0.0.1:1/\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{seen}",
            seen.len()
        )
        .unwrap();
        seen
    });
    (url, handle)
}

fn request(url: &str, header: &str, value: &str) -> Request {
    Request::Http {
        client: "test".into(),
        method: "GET".into(),
        url: url.into(),
        headers: BTreeMap::from([(header.to_string(), value.to_string())]),
        body: String::new(),
    }
}

const LOCAL: Config = Config {
    allow_local_http: true,
};
const AUTH: &str = "Bearer {{kluisje:test key}}";

fn yes() -> Fake {
    Fake {
        allow: true,
        ..Fake::default()
    }
}

fn error(response: Response) -> String {
    match response {
        Response::Error { message } => message,
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn the_server_gets_the_key_and_the_ai_does_not() {
    let (url, seen) = server("200 OK");
    let host = yes();
    let response = handle(&host, LOCAL, request(&url, "Authorization", AUTH));
    assert!(seen.join().unwrap().contains(&format!("Bearer {FAKE}")));
    let everything = serde_json::to_string(&response).unwrap();
    assert!(!everything.contains(FAKE), "{everything}");
    assert!(everything.contains("hidden by Keyvault"));
    assert!(!host.log.lock().unwrap().concat().contains(FAKE));
}

#[test]
fn redirects_are_not_followed() {
    let (url, _seen) = server("302 Found");
    let response = handle(&yes(), LOCAL, request(&url, "Authorization", AUTH));
    assert!(matches!(response, Response::Http { status: 302, .. }));
}

#[test]
fn other_websites_are_refused_without_asking() {
    let host = yes();
    let message = error(handle(
        &host,
        LOCAL,
        request("https://evil.example/", "Authorization", AUTH),
    ));
    assert!(message.contains("may not be sent"));
    assert!(host.asked.lock().unwrap().is_empty());
}

#[test]
fn a_refusal_sends_nothing() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let message = error(handle(
        &Fake::default(),
        LOCAL,
        request(&url, "Authorization", AUTH),
    ));
    assert!(message.contains("did not allow"));
    assert!(listener.accept().is_err());
}

#[test]
fn unsafe_requests_are_refused() {
    let host = yes();
    let ok = "https://127.0.0.1/";
    for bad in [
        request("http://127.0.0.1.evil.example/", "Authorization", AUTH),
        request("https://127.0.0.1@evil.example/", "Authorization", AUTH),
        request("https://127.0.0.1/?k={{kluisje:test key}}", "Accept", "x"),
        request(ok, "Host", AUTH),
        request(ok, "Accept-Encoding", AUTH),
        request(ok, "Accept", "no secret here"),
        request(ok, "Authorization", "{{kluisje:unknown}}"),
    ] {
        error(handle(&host, LOCAL, bad));
    }
    assert!(host.asked.lock().unwrap().is_empty());
}

#[test]
fn plain_http_is_refused_in_the_real_app() {
    let message = error(handle(
        &yes(),
        Config::default(),
        request("http://127.0.0.1/", "Authorization", AUTH),
    ));
    assert!(message.contains("https"));
}

fn command(args: &[&str]) -> Request {
    Request::Run {
        client: "test".into(),
        program: "cmd".into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: None,
        secret_env: BTreeMap::from([("MY_KEY".to_string(), "test key".to_string())]),
    }
}

#[test]
fn commands_are_off_unless_enabled() {
    let message = error(handle(&yes(), LOCAL, command(&["/c", "echo hi"])));
    assert!(message.contains("switched off"));
}

#[cfg(windows)]
#[test]
fn command_output_is_filtered() {
    let host = Fake {
        commands: true,
        ..yes()
    };
    match handle(&host, LOCAL, command(&["/c", "echo %MY_KEY%"])) {
        Response::Run { code, stdout, .. } => {
            assert_eq!(code, Some(0));
            assert!(stdout.contains("hidden by Keyvault"), "{stdout}");
            assert!(!stdout.contains(FAKE));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn domains_are_cleaned() {
    assert_eq!(
        normalize_domain(" https://Api.Example.com/v1 ").as_deref(),
        Some("api.example.com")
    );
    assert_eq!(normalize_domain("*.example.com"), None);
    assert_eq!(normalize_domain("nonsense"), None);
}

#[test]
fn encoded_forms_are_hidden_too() {
    let encoded = data_encoding::BASE64.encode(FAKE.as_bytes());
    assert!(!scrub(&encoded, &[FAKE]).contains(&encoded));
}

#[cfg(windows)]
#[test]
fn the_pipe_carries_a_request_and_refuses_a_second_server() {
    let name = format!(r"\\.\pipe\kluisje-test-{}", std::process::id());
    pipe::serve(&name, |_| Response::Done).unwrap();
    assert!(pipe::serve(&name, |_| Response::Done).is_err());
    for _ in 0..3 {
        assert!(matches!(
            pipe::call(&name, &Request::ListSecrets),
            Ok(Response::Done)
        ));
    }
}

#[test]
fn a_whole_website_covers_its_subdomains_only() {
    use crate::{covers, site_of};
    assert_eq!(
        site_of("https://platform.openai.com/keys").unwrap(),
        "openai.com"
    );
    assert_eq!(site_of("www.shop.co.uk").unwrap(), "shop.co.uk");
    assert_eq!(site_of("me.github.io").unwrap(), "me.github.io");
    assert!(covers("openai.com", "api.openai.com"));
    assert!(covers("api.github.com", "api.github.com"));
    assert!(!covers("api.github.com", "evil.api.github.com"));
    assert!(!covers("openai.com", "evilopenai.com"));
    assert!(!covers("openai.com", "openai.com.evil.example"));
    assert!(!covers("github.io", "someone.github.io"));
    assert!(!covers("co.uk", "shop.co.uk"));
}
