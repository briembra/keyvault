# Using Keyvault with AI tools

AI tools can **use** the secret keys you choose. They are never given the value.

## Set it up

1. Add a secret key: a name, the key and the normal website, such as `openai.com`.
   AI tools may send the key to that website and its subdomains, nowhere else.
2. AI access is on in a new safe. A recognised key (OpenAI, Anthropic, ...) is wired to its own website when you add it; wire other keys on the canvas.
3. Restart your AI tool once. At every start `Kluisje.exe` adds itself as an MCP
   server to Claude Code, Claude Desktop, Cursor, Codex and Antigravity, if they
   are installed. It changes only its own `kluisje` entry and keeps the previous
   file as `<name>.kluisje-backup`.

## The rule in your instructions

So that the AI actually uses Keyvault, the app also adds a short block to
`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md` and `~/.gemini/GEMINI.md`, between
`<!-- keyvault:start -->` and `<!-- keyvault:end -->`. It says: use Keyvault for
API keys, and never ask for card numbers or passwords. The rest of the file is
left alone. Cursor and Claude Desktop keep such instructions inside the app, so
there you add it yourself.

Switching a tool off under **AI tools** removes both and stops them from coming
back. To add Keyvault to another tool, use the command `C:\path\to\Kluisje.exe`
with the argument `mcp`. Keep the app open while the AI works.

## What the AI can do

| Tool | What it gets | Asked? |
|---|---|---|
| `list_secrets` | names and allowed websites | no |
| `http_request` | the server's answer, with the key filtered out | yes (once, or for an hour) |
| `run_command` | the program's output, with the key filtered out | every time; off by default |

`{{kluisje:NAME}}` works only in **headers**, only over **https**, and only to
the websites you listed. Redirects are not followed.

## Command line

```
kluisje-cli list
kluisje-cli http GET https://api.openai.com/v1/models -H "Authorization: Bearer {{kluisje:OpenAI key}}"
kluisje-cli run -e API_KEY=NAME -- program arguments
kluisje-cli off
```

`off` is the emergency stop.
