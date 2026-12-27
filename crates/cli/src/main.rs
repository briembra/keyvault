//! Command line and MCP server. It never holds a secret: it only passes
//! requests to the running Keyvault app.

use std::collections::BTreeMap;

use kluisje_broker::{mcp, pipe, Request, Response};

const HELP: &str = "kluisje-cli: use secrets from Keyvault without seeing them

  kluisje-cli mcp                    start the MCP server for AI tools
  kluisje-cli list                   names of secrets AI tools may use
  kluisje-cli http METHOD URL -H \"Authorization: Bearer {{kluisje:NAME}}\" [--body TEXT]
  kluisje-cli run -e VARIABLE=NAME -- PROGRAM [ARGUMENTS]
  kluisje-cli off                    turn off all AI access
";

fn ask(request: &Request) -> Result<Response, String> {
    pipe::call(&pipe::client_name(), request)
}

fn parse(args: &[String]) -> Result<Request, String> {
    let client = "kluisje-cli".to_string();
    let mut args = args.iter();
    let mut next = || args.next().cloned().ok_or_else(|| HELP.to_string());
    match next()?.as_str() {
        "list" => Ok(Request::ListSecrets),
        "off" => Ok(Request::TurnOff),
        "http" => {
            let (method, url) = (next()?, next()?);
            let mut headers = BTreeMap::new();
            let mut body = String::new();
            while let Ok(flag) = next() {
                match flag.as_str() {
                    "-H" => {
                        let header = next()?;
                        let (name, value) = header.split_once(':').ok_or(HELP)?;
                        headers.insert(name.trim().into(), value.trim().into());
                    }
                    "--body" => body = next()?,
                    _ => return Err(HELP.into()),
                }
            }
            Ok(Request::Http {
                client,
                method,
                url,
                headers,
                body,
            })
        }
        "run" => {
            let mut secret_env = BTreeMap::new();
            loop {
                match next()?.as_str() {
                    "-e" => {
                        let pair = next()?;
                        let (variable, name) = pair.split_once('=').ok_or(HELP)?;
                        secret_env.insert(variable.into(), name.into());
                    }
                    "--" => break,
                    _ => return Err(HELP.into()),
                }
            }
            let program = next()?;
            let rest = std::iter::from_fn(|| next().ok()).collect();
            let cwd = std::env::current_dir()
                .ok()
                .map(|d| d.display().to_string());
            Ok(Request::Run {
                client,
                program,
                args: rest,
                cwd,
                secret_env,
            })
        }
        _ => Err(HELP.into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mcp") {
        mcp::serve();
        return;
    }
    let code = match parse(&args).and_then(|r| ask(&r)) {
        Ok(Response::Secrets { secrets }) => {
            for s in secrets {
                println!("{}  ->  {}", s.name, s.allowed_domains.join(", "));
            }
            0
        }
        Ok(Response::Http { status, body, .. }) => {
            println!("status {status}\n{body}");
            i32::from(status >= 400)
        }
        Ok(Response::Run {
            code,
            stdout,
            stderr,
        }) => {
            print!("{stdout}");
            eprint!("{stderr}");
            code.unwrap_or(1)
        }
        Ok(Response::Done) => {
            println!("AI access is off.");
            0
        }
        Ok(Response::Error { message }) | Err(message) => {
            eprintln!("{message}");
            1
        }
    };
    std::process::exit(code);
}
