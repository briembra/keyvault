# Keyvault

**AI tools can use your API keys without ever seeing them.**

A local, open-source vault for API keys, passwords and cards on Windows. Your AI
tool asks Keyvault to make the request. Keyvault asks you, adds the key, and
hands back only the answer.

![Keyvault: the vault as a 3D network of AI tools, keys and the websites they may travel to](docs/screenshot.png)

> **Early development.** The code has had no independent security review and the
> exe is not code signed. Read [the threat model](docs/threat-model.md) before you
> put a real secret in it.

## Install with your AI agent

Paste this into Claude Code, Codex, Cursor or Antigravity:

```text
Install Keyvault from https://github.com/briembra/keyvault on this Windows PC.

1. Download Kluisje.exe and SHA256SUMS.txt from the latest release:
   https://github.com/briembra/keyvault/releases/latest
2. Check that the SHA256 of the exe matches SHA256SUMS.txt. If it does not, stop.
3. Put the exe in a folder "Keyvault" in my user profile folder and make a Start
   menu shortcut called "Keyvault" for it.
4. Start it. Do not click through any Windows warning for me. If SmartScreen
   appears, tell me, and I decide.
5. Do not type any key, password or card number anywhere. I add those myself.
6. Tell me to restart you, so that you can see the "kluisje" MCP server.
```

## Install by hand

Download `Kluisje.exe` from [the latest release](https://github.com/briembra/keyvault/releases/latest),
put it in a folder where it can stay, and start it. Windows 11 already has
everything it needs. Because the exe is not signed, SmartScreen may warn you.

The file is still called `Kluisje.exe`, after the working name. So are the MCP
server and the `{{kluisje:NAME}}` placeholder.

## How it works

1. **Add a key:** a name, the key and the normal website, such as `openai.com`.
   Known keys are recognised.
2. **Keyvault connects itself** to Claude Code, Claude Desktop, Cursor, Codex and
   Antigravity. Switch any of them off under **AI tools**.
3. **It tells your agent to use it.** A short, marked block goes into `CLAUDE.md`,
   `AGENTS.md` or `GEMINI.md`: use Keyvault for keys, never ask for card numbers
   or passwords. Switching the tool off removes it.
4. **You stay in charge.** Every request asks you first. **Stop all AI** closes
   everything at once.

AI tools can only use **secret keys**, and only towards the websites you named.
**Passwords, cards and notes are never given to AI.** You copy those yourself.

More in [Using Keyvault with AI tools](docs/ai-tools.md).

## Principles

- Local first: no account, no cloud, no telemetry.
- No password to type: the app opens by itself for your Windows account. Read what
  that costs in [the threat model](docs/threat-model.md).
- Only well-known cryptography from existing libraries.
- Honest about limits.

## Build and test

Needs [Rust](https://rustup.rs) and the Visual Studio C++ Build Tools.

```
cargo test
cargo build --release
```

The app is then at `target/release/Kluisje.exe`. The built 3D screen is in the
repository, so you only need Node when you change it: see
[apps/desktop/vault3d](apps/desktop/vault3d/README.md).

## License

Apache-2.0, see [LICENSE](LICENSE). Contains three.js (MIT) and the B612 fonts
(SIL OFL).
