"use strict";

const call = (command, args) => window.__TAURI__.core.invoke(command, args);
const app = document.getElementById("app");
const nav = document.getElementById("nav");
const KINDS = ["SecretKey", "Password", "Card", "Note"];
let current = ""; // name of the screen on show

// Builds elements without innerHTML, so stored text can never become markup.
function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter(c => c !== null && c !== false));
  return node;
}

const p = (text, cls = "") => el("p", { textContent: text, className: cls });
const h1 = text => el("h1", { textContent: text });
const row = (...buttons) => el("div", { className: "row" }, ...buttons);
const errorLine = () => el("p", { className: "error", role: "alert" });

function button(text, action, cls = "") {
  const b = el("button", { textContent: text, className: cls, type: "button" });
  b.addEventListener("click", async () => {
    b.disabled = true;
    try { await action(b); } catch (e) { fail(e); } finally { b.disabled = false; }
  });
  return b;
}

function fail(error) {
  if (current === "home" && board) return board.say(String(error));
  const line = app.querySelector(".error") || app.appendChild(errorLine());
  line.textContent = String(error);
  line.scrollIntoView({ block: "nearest" });
}

function field(label, props = {}, tag = "input") {
  const input = el(tag, { autocomplete: "off", spellcheck: false, ...props });
  input.id = "f" + Math.random().toString(36).slice(2);
  return { input, nodes: [el("label", { htmlFor: input.id, textContent: label }), input] };
}

function screen(name, ...nodes) {
  if (name !== "home") board?.leave();
  current = name;
  nav.hidden = !["home", "items", "list", "form", "trash", "sheet-again", "ai", "tools"].includes(name);
  document.body.dataset.screen = name;
  app.ariaLive = name === "home" ? "off" : "polite"; // the home screen has its own status line
  for (const b of nav.querySelectorAll("button")) b.classList.toggle("on", b.dataset.screen === name);
  app.replaceChildren(...nodes.flat().filter(c => c !== null && c !== false));
  app.querySelector("input")?.focus();
}

// Enter presses the main button.
app.addEventListener("keydown", e => {
  if (e.key === "Enter" && e.target.tagName === "INPUT") app.querySelector("button.main")?.click();
});

function welcome() {
  screen("welcome", h1(T.welcome), p(T.welcomeText), row(
    button(T.start, async () => { await call("create"); await home(); }, "main"),
    button(T.haveBackup, async () => {
      if (await call("restore_backup")) { locked(); app.append(p(T.restored)); }
    })), errorLine());
}

// Not part of the first start: made later from "All items" when wanted.
function sheet(code) {
  const check = field(T.checkBlock);
  const blocks = code.split("-");
  const shown = blocks.slice(0, 4).join("-") + "\n" + blocks.slice(4).join("-");
  screen("sheet-again", h1(T.sheet),
    el("div", { className: "box" }, p("Keyvault"), p(T.sheetText), p(shown, "code"), p(T.sheetWarn)),
    check.nodes,
    row(button(T.print, () => window.print()), button(T.next, () => {
      if (check.input.value.trim().toUpperCase() !== blocks[1]) throw T.checkWrong;
      return home();
    }, "main")), errorLine());
}

// Only seen for a safe that still has a sentence, or one brought from elsewhere.
function locked() {
  const password = field(T.yourSentence, { type: "password" });
  screen("locked", h1(T.locked), p(T.lockedText, "soft"), password.nodes, row(
    button(T.open, async () => { await call("unlock", { password: password.input.value }); await home(); }, "main"),
    button(T.useSheet, forgot)), errorLine());
}

function forgot() {
  const code = field(T.sheetCode);
  screen("forgot", h1(T.forgotTitle), p(T.forgotText), code.nodes,
    row(button(T.next, async () => {
      await call("recover", { code: code.input.value });
      await home();
    }, "main"), button(T.back, locked)), errorLine());
}

async function itemsScreen() {
  const items = await call("items", { trash: false });
  const tiles = el("div", { className: "tiles" }, ...KINDS.map(kind => {
    const b = button("", () => list(kind));
    b.append(T.kinds[kind], el("small", { textContent: `${items.filter(i => i.kind === kind).length} ${T.saved}` }));
    return b;
  }));
  screen("items", h1(T.allItems), tiles, row(
    button(T.add, () => form(null, "Password"), "main"),
    button(T.newSheet, async () => sheet(await call("new_code"))),
    button(T.back, home)), errorLine());
}

async function list(kind) {
  const items = (await call("items", { trash: false })).filter(i => i.kind === kind);
  screen("list", h1(T.kinds[kind]), p(T.help[kind], "soft"),
    items.length ? items.map(i => card(i, () => list(kind))) : p(T.nothing, "soft"),
    row(button(T.add, () => form(null, kind), "main"), button(T.back, home)), errorLine());
}

function card(item, refresh) {
  const secret = el("p", { className: "code", hidden: true });
  const note = p("", "soft");
  const copy = what => async () => {
    note.textContent = T.copied(await call("copy", { id: item.id, what }));
  };
  const show = button(T.show, async b => {
    if (secret.hidden) secret.textContent = await call("reveal", { id: item.id });
    else secret.textContent = "";
    secret.hidden = !secret.hidden;
    b.textContent = secret.hidden ? T.show : T.hide;
  });
  return el("div", { className: "box" },
    el("b", { textContent: item.name }),
    item.username && el("div", { className: "soft", textContent: item.username }),
    item.card_holder && el("div", { className: "soft", textContent: item.card_holder }),
    item.card_expiry && el("div", { className: "soft", textContent: item.card_expiry }),
    item.notes && el("div", { className: "soft", textContent: item.notes }),
    item.ai_allowed && el("div", { className: "soft badge", textContent: T.aiBadge + item.allowed_domains.join(", ") }),
    secret,
    row(button(T.copy, copy("secret"), "main"), show, button(T.edit, () => form(item, item.kind)),
      item.username && button(T.copyName, copy("username")),
      item.has_totp && button(T.showCode, async () => {
        const [value, left] = await call("code", { id: item.id });
        note.textContent = `${value.slice(0, 3)} ${value.slice(3)} — ${T.codeLeft(left)}`;
      }),
      item.has_totp && button(T.copyCode, copy("code")),
      item.url && button(T.web, () => call("open_website", { id: item.id })),
      button(T.remove, async () => { await call("trash", { id: item.id }); await refresh(); }, "danger")),
    note);
}

function form(item, kind) {
  const what = field(T.what, {}, "select");
  what.input.append(...KINDS.map(k => el("option", { value: k, textContent: T.one[k] })));
  what.input.value = kind;

  const name = field(T.name, { value: item?.name ?? "" });
  const username = field(T.username, { value: item?.username ?? "" });
  const secretBox = el("div");
  const url = field(T.website, { value: item?.url ?? "" });
  const holder = field(T.holder, { value: item?.card_holder ?? "" });
  const expiry = field(T.expiry, { value: item?.card_expiry ?? "", placeholder: "08/29" });
  const notes = field(T.notes, { value: item?.notes ?? "" }, "textarea");
  const help = p("", "soft");
  let secret;
  let maker = ""; // website of a recognised key

  const code = field(T.totp, { type: "password" });
  const removeCode = el("input", { type: "checkbox", className: "check" });
  const codeParts = { nodes: [...code.nodes, ...(item?.has_totp ? [el("label", {}, removeCode, " " + T.totpRemove)] : [])] };

  const aiAllowed = el("input", { type: "checkbox", checked: item?.ai_allowed ?? false, className: "check" });
  const domains = field(T.aiDomains, { value: (item?.allowed_domains ?? []).join(" "), placeholder: T.aiDomainsHint });
  const aiParts = { nodes: [el("label", {}, aiAllowed, " " + T.aiAllow), ...domains.nodes] };

  // A new secret key asks for three things only: name, key and the normal website.
  const site = field(T.website, { placeholder: T.siteHint });
  const siteBox = el("div", {}, ...site.nodes, p(T.siteNote, "soft"));

  const group = (parts, kinds) => ({ node: el("div", {}, ...parts.nodes), kinds });
  const groups = [group(username, ["Password"]), group(url, ["Password", "SecretKey"]),
    group(holder, ["Card"]), group(expiry, ["Card"]), group(notes, ["Password", "Card", "SecretKey"]), group(aiParts, ["SecretKey"]), group(codeParts, ["Password"])];

  function arrange() {
    const k = what.input.value;
    const typed = secret?.input.value ?? "";
    secret = k === "Note"
      ? field(T.secretLabel[k], { rows: 6 }, "textarea")
      : field(T.secretLabel[k], { type: "password" });
    secret.input.value = typed;
    // Recognise a pasted key or card number while adding.
    secret.input.addEventListener("input", async () => {
      if (item) return;
      const found = await call("recognise", { value: secret.input.value });
      if (!found) return;
      if (!name.input.value) name.input.value = found.name;
      maker = found.domain;
      if (!site.input.value && found.domain) site.input.value = found.domain;
      if (!domains.input.value && found.domain) { domains.input.value = found.domain; aiAllowed.checked = true; }
      if (found.kind !== what.input.value) { what.input.value = found.kind; arrange(); secret.input.focus(); }
    });
    secretBox.replaceChildren(...secret.nodes, ...(item ? [p(T.keepEmpty, "soft")] : []));
    const simple = !item && k === "SecretKey";
    groups.forEach(g => { g.node.hidden = simple || !g.kinds.includes(k); });
    siteBox.hidden = !simple;
    help.textContent = T.help[k];
  }
  what.input.addEventListener("change", arrange);
  arrange();

  screen("form", h1(item ? T.editTitle : T.addTitle), what.nodes, help, name.nodes, groups[0].node, secretBox,
    siteBox, groups.slice(1).map(g => g.node),
    row(button(T.save, async () => {
      const k = what.input.value;
      const only = (kinds, f) => kinds.includes(k) ? f.input.value : "";
      const simple = !item && k === "SecretKey";
      const typed = simple ? site.input.value.trim() : domains.input.value;
      const ai = k === "SecretKey" && (simple ? !!typed : aiAllowed.checked);
      const wanted = typed.toLowerCase().split(/[\s,]+/).filter(Boolean);
      const widens = ai && (!item?.ai_allowed || wanted.some(d => !item.allowed_domains.includes(d)));
      const onlyMaker = !item && maker && wanted.join() === maker;
      if (widens && !onlyMaker && !await confirmItIsYou()) return;
      await call("save", { id: item?.id ?? null, form: {
        ai_allowed: ai, domains: ai ? typed : "",
        totp: only(["Password"], code), remove_totp: removeCode.checked,
        kind: k, name: name.input.value, secret: secret.input.value,
        username: only(["Password"], username), url: only(["Password", "SecretKey"], url),
        card_holder: only(["Card"], holder), card_expiry: only(["Card"], expiry),
        notes: only(["Password", "Card", "SecretKey"], notes)
      } });
      await list(k);
    }, "main"), button(T.cancel, home)), errorLine());
  name.input.focus();
}

async function trashScreen() {
  const items = await call("items", { trash: true });
  screen("trash", h1(T.trash), p(T.trashText, "soft"),
    items.length ? items.map(i => el("div", { className: "box" },
      el("b", { textContent: i.name }),
      row(button(T.restore, async () => { await call("restore", { id: i.id }); await trashScreen(); })))) : p(T.nothing, "soft"),
    row(button(T.back, home)), errorLine());
}

async function makeBackup() {
  if (await call("backup")) app.append(p(T.backupDone));
}

// A window on top of the screen; resolves with whatever close() is given.
function modal(build) {
  return new Promise(resolve => {
    const box = el("div", { className: "box" });
    const overlay = el("div", { className: "overlay", role: "dialog", ariaModal: "true" }, box);
    const close = value => { overlay.remove(); resolve(value); };
    build(box, close);
    document.body.append(overlay);
    box.querySelector("input")?.focus();
  });
}

function confirmItIsYou() {
  return modal((box, close) => {
    const error = errorLine();
    const cancel = button(T.cancel, () => close(false));
    box.append(h1(T.confirmTitle), p(T.confirmText), row(button(T.confirm, async () => {
      try { await call("prove"); close(true); }
      catch (e) { error.textContent = String(e); }
    }, "main"), cancel), error);
    setTimeout(() => cancel.focus(), 0);
  });
}

async function aiScreen() {
  const state = await call("ai_state");
  const change = (enabled, commands) => async () => {
    if ((enabled && !state.enabled) || (commands && !state.commands)) {
      if (!await confirmItIsYou()) return;
    }
    await call("set_ai", { enabled, commands });
    await aiScreen();
  };
  const tools = await call("connections");
  const connect = (connected, name = null) => async () => {
    try { await call("set_connected", { connected, name }); }
    finally { await aiScreen(); }
  };
  screen("ai", h1(T.aiTools), p(T.aiText),
    el("div", { className: "box" }, el("b", { textContent: state.enabled ? T.aiOn : T.aiOff }),
      row(state.enabled ? button(T.turnOff, change(false, false), "stop") : button(T.turnOn, change(true, false), "main"),
        state.enabled && (state.commands ? button(T.commandsOff, change(true, false)) : button(T.commandsOn, change(true, true), "danger"))),
      state.enabled && p(T.commandsText, "soft")),
    el("div", { className: "box" }, el("b", { textContent: T.connectTitle }), p(T.connectText, "soft"),
      ...(tools.length ? tools.map(t => el("div", { className: "link" },
        el("span", { textContent: `${t.name}: ${t.connected ? T.connected : T.notConnected}` }),
        button(t.connected ? T.turnToolOff : T.connect, connect(!t.connected, t.name)))) : [p(T.noTools)]),
      tools.length ? row(
        tools.some(t => !t.connected) && button(T.connectAll, connect(true), "main"),
        tools.some(t => t.connected) && button(T.disconnectAll, connect(false))) : null),
    el("h2", { textContent: T.happened }),
    state.log.length ? state.log.map(([at, line]) =>
      el("div", { className: "box" }, el("small", { className: "soft", textContent: new Date(at * 1000).toLocaleString() }), el("div", { textContent: line })))
      : p(T.quiet, "soft"), errorLine());
}

let asking = false;
async function checkQuestions() {
  if (asking) return;
  const q = await call("pending");
  if (!q) return;
  asking = true;
  await modal((box, close) => {
    const error = errorLine();
    const reply = choice => async () => {
      try {
        if (choice !== "no" && (q.is_command || choice === "hour") && !await confirmItIsYou()) return;
        await call("answer", { id: q.id, choice });
        close();
      } catch (e) {
        error.textContent = String(e);
      }
    };
    // Close by itself when the question expires or the safe locks.
    const watch = setInterval(async () => {
      if ((await call("pending"))?.id !== q.id) { clearInterval(watch); close(); }
    }, 1000);
    const no = button(T.no, reply("no"), "main");
    box.append(h1(q.is_command ? T.wantsRun : T.wants),
      p(T.who + q.client), p(T.which + q.keys.join(", ")), p(T.does), p(q.what, "code small"),
      p(q.is_command ? T.runNote : T.wantsNote, "soft"),
      row(no, button(T.once, reply("once")), !q.is_command && button(T.hour, reply("hour"))), error);
    setTimeout(() => no.focus(), 0);
  });
  document.querySelectorAll(".overlay").forEach(o => o.remove());
  asking = false;
  if (current === "home") await home(); // show the new log line
}
setInterval(() => checkQuestions().catch(() => { asking = false; }), 700);

async function toolsScreen() {
  const box = (title, text, ...rest) => el("div", { className: "box" }, el("h2", { textContent: title }), p(text, "soft"), ...rest);

  const importResult = el("div");
  const importer = button(T.importButton, async () => {
    const done = await call("import");
    if (!done) return;
    importResult.replaceChildren(p(T.imported(done.added, done.skipped)), p(T.importWarn, "error"),
      row(button(T.deleteFile, async () => { await call("delete_imported"); importResult.replaceChildren(p(T.deleted)); }, "danger")));
  }, "main");

  const scanResult = el("div");
  const scanner = button(T.scanButton, async () => {
    const found = await call("scan_folder");
    if (!found) return;
    if (!found.length) return scanResult.replaceChildren(p(T.scanNone));
    const boxes = found.map(() => el("input", { type: "checkbox", checked: true, className: "check" }));
    const replace = el("input", { type: "checkbox", className: "check" });
    scanResult.replaceChildren(
      ...found.map((f, i) => el("label", { className: "box" }, boxes[i], ` ${f.name} (${f.hint})`,
        el("small", { className: "soft", textContent: ` ${f.file}, line ${f.line}` }))),
      el("label", {}, replace, " " + T.scanReplace),
      row(button(T.scanSave, async () => {
        const chosen = boxes.flatMap((b, i) => b.checked ? [i] : []);
        const done = await call("save_found", { chosen, replace: replace.checked });
        scanResult.replaceChildren(p(T.scanDone(done.saved, done.replaced)));
      }, "main")));
  });

  const checkResult = el("div");
  const checker = button(T.checkButton, async () => {
    const advice = await call("health_check");
    checkResult.replaceChildren(...(advice.length
      ? advice.map(a => el("div", { className: "box" }, el("b", { textContent: a.name }), el("div", { textContent: a.message })))
      : [p(T.allGood)]));
  });
  const leakResult = el("div");
  const leaker = button(T.leakButton, async () => {
    leakResult.replaceChildren(p(T.busy, "soft"));
    try {
      const names = await call("leak_check");
      leakResult.replaceChildren(...(names.length ? names.map(n => p(T.leakFound + n, "error")) : [p(T.leakNone)]));
    } catch (e) {
      leakResult.replaceChildren();
      throw e;
    }
  });

  screen("tools", h1(T.tools),
    box(T.importTitle, T.importText, row(importer), importResult),
    box(T.scanTitle, T.scanText, row(scanner), scanResult),
    box(T.checkTitle, T.checkText, row(checker), checkResult, p(T.leakText, "soft"), row(leaker), leakResult),
    errorLine());
}

const bigger = document.getElementById("bigger");
bigger.textContent = "Aa";
bigger.title = T.bigger;
bigger.setAttribute("aria-label", T.bigger);

const motion = document.getElementById("motion");
motion.append(icon("M9 6v12M15 6v12"));
function nameMotion() {
  const text = isCalm() ? T.motionOn : T.motionOff;
  motion.title = text;
  motion.setAttribute("aria-label", text);
  motion.replaceChildren(icon(isCalm() ? "M8 5.500l10 6.500l-10 6.500z" : "M9 6v12M15 6v12"));
}
motion.addEventListener("click", () => setMotion(isCalm()));
function setBig(on) {
  document.body.classList.toggle("big", on);
  bigger.setAttribute("aria-pressed", on);
}
bigger.addEventListener("click", () => {
  const on = !document.body.classList.contains("big");
  localStorage.setItem("big", on ? "1" : "");
  setBig(on);
});
setBig(localStorage.getItem("big") === "1");

// The rail on the left. The word shows on hover and is read aloud by screen readers.
function railButton(label, name, path, action) {
  const b = button("", action);
  b.append(icon(path));
  b.title = label;
  b.setAttribute("aria-label", label);
  b.dataset.screen = name;
  return b;
}
nav.append(
  railButton(T.home, "home", "M5 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4M19 11a2 2 0 1 0 0-4 2 2 0 0 0 0 4M9 20a2 2 0 1 0 0-4 2 2 0 0 0 0 4M7 6l10 3M6 8l2.5 8M17.5 10.500 10.500 16.500", home),
  railButton(T.allItems, "items", "M4 6h16M4 12h16M4 18h16", itemsScreen),
  railButton(T.aiTools, "ai", "M12 3v3M7 6h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2M9 11v2M15 11v2", aiScreen),
  railButton(T.tools, "tools", "M14.500 6.500a4 4 0 0 0-5 5L4 17l3 3 5.500-5.500a4 4 0 0 0 5-5l-3 3-3-3z", toolsScreen),
  railButton(T.trash, "trash", "M5 7h14M10 4h4M7 7l1 13h8l1-13", trashScreen),
  railButton(T.backup, "backup", "M12 4v10M8 10l4 4 4-4M5 19h14", makeBackup));

// The command line may have switched AI off while the window was in the background.
window.addEventListener("focus", () => {
  if (current === "home" && !document.querySelector(".overlay")) home(true).catch(fail);
});

applyMotion();
call("status").then(s => s === "new" ? welcome() : s === "locked" ? locked() : home()).catch(fail);
