//! A small MCP server over standard input and output: one JSON message per line.

use std::io::{BufRead, Write};

use crate::{pipe, Request, Response};
use serde_json::{json, Value};

fn tools() -> Value {
    let strings = json!({ "type": "object", "additionalProperties": { "type": "string" } });
    json!([
        {
            "name": "list_secrets",
            "description": "Names of the secrets you may use, and the websites each may be sent to. Values are never shown.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "http_request",
            "description": "Send an HTTPS request that uses a secret. Write {{kluisje:NAME}} inside a header value, for example \"Bearer {{kluisje:OpenAI key}}\". The user may be asked to approve. Redirects are not followed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "method": { "type": "string" },
                    "url": { "type": "string" },
                    "headers": strings,
                    "body": { "type": "string" }
                },
                "required": ["method", "url", "headers"]
            }
        },
        {
            "name": "run_command",
            "description": "Run a program with secrets as environment variables (no shell, 60 seconds). Off unless the user enabled it, and approved every time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "program": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "cwd": { "type": "string" },
                    "secret_env": strings
                },
                "required": ["program", "secret_env"]
            }
        }
    ])
}

fn call_tool(client: &str, params: &Value) -> Result<String, String> {
    let mut arguments = params.get("arguments").cloned().unwrap_or(json!({}));
    let action = match params["name"].as_str() {
        Some("list_secrets") => "list_secrets",
        Some("http_request") => "http",
        Some("run_command") => "run",
        _ => return Err("Unknown tool.".into()),
    };
    let object = arguments
        .as_object_mut()
        .ok_or("Arguments must be an object.")?;
    // Set after the caller's arguments, so these cannot be overridden.
    object.insert("action".into(), action.into());
    object.insert("client".into(), client.into());
    let request: Request =
        serde_json::from_value(arguments).map_err(|e| format!("Wrong arguments: {e}"))?;
    match pipe::call(&pipe::client_name(), &request)? {
        Response::Error { message } => Err(message),
        response => serde_json::to_string_pretty(&response).map_err(|e| e.to_string()),
    }
}

/// Returns nothing for notifications, which get no answer.
fn answer(client: &mut String, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match message["method"].as_str()? {
        "initialize" => {
            if let Some(name) = params["clientInfo"]["name"].as_str() {
                *client = name.to_string();
            }
            json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "kluisje", "version": env!("CARGO_PKG_VERSION") }
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let (text, failed) = match call_tool(client, params) {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => {
            return Some(json!({
                "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": "Method not found" }
            }))
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

pub fn serve() {
    let mut client = String::from("An AI tool");
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(reply) = answer(&mut client, &message) {
            if writeln!(out, "{reply}").and_then(|()| out.flush()).is_err() {
                break;
            }
        }
    }
}
