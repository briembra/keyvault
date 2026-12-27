# Threat model

What Keyvault tries to protect against, and what it cannot.

## What we protect

Passwords, card details, secret keys, notes, and also item names and website
addresses.

## Protected against

| Threat | How |
|---|---|
| Someone copies the vault file (theft, cloud sync, backup) | Everything in every item is encrypted. A random data key encrypts items; that key is wrapped with a random password that Windows encrypts for your account (DPAPI). The vault file alone cannot be opened. |
| Someone edits the vault file | Authenticated encryption (XChaCha20-Poly1305), bound to the vault id and item id. Changed or moved records are rejected. |
| You move to a new computer | The recovery sheet (a random 160-bit code) opens a backup. Make one under All items. |
| An AI tool reads your project files | Secrets live in the vault, not in `.env` files. The scanner finds keys left there. |
| An AI tool asks for a secret | There is no "give me the value" action. |
| An AI tool sends a key to the wrong website | Each key has a list of allowed websites. Https only, headers only, no redirects. A whole website, such as openai.com, includes its subdomains; a longer address is matched exactly. |
| A program that moves your mouse clicks "Allow" | Giving AI more access, allowing for an hour and every command ask "Are you sure?". This stops accidents, not a program that controls your mouse. |
| Another Windows user talks to the app | The local pipe only admits your account and Windows itself; remote connections are refused. |

## Not protected against

- **Any program or AI running as your Windows user.** There is no sentence to type:
  the key is stored for your account, so such a program can ask Windows to decrypt it
  and read every item. An AI tool with a terminal can do this. The broker keeps
  secrets out of AI conversations; it does not keep them from software on your PC.
- **Someone using your unlocked Windows account.** The app opens by itself.
- **A single "Just once" request.** It needs only a click, so a program that controls
  your mouse could allow one request to a website you listed.
- **A program that controls your screen** can press "Show" or "Copy" while the
  safe is open.
- **An allowed website misusing what it receives**, or an AI doing harm with a
  valid request (deleting data, spending money). Read what you approve.
- **The name of the AI tool** in the question is what the tool calls itself.
- **Malware, or an AI with a full shell, running as your user.** While the vault is
  unlocked it could read process memory, watch the screen or log keystrokes.
- **Output filtering can be bypassed.** A program that receives a key can encode it
  before printing it. Sending requests through the broker is the safer path.
- **Rolling back or deleting.** Someone who can write the vault file can replace it
  with an older copy or remove records. Encryption does not detect this. Keep backups.
- **Copies in memory.** Secrets are wiped where the code controls them, but the
  operating system, libraries and the user interface may keep copies.
- **Losing your Windows account without a recovery sheet.** The data is then gone.

## Rules for contributors

1. No home-made cryptography.
2. Secrets never appear in logs, error messages or `Debug` output.
3. Tests use fake values only.
4. AI access is on in a new safe, but no key is reachable until it is wired to a website. A recognised key is wired to its maker when added; every request still asks first. "Stop all AI" switches everything off.
