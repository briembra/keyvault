"use strict";

// The home screen: the safe as a 3D space, with a list, a side panel and a toolbar on top.
// Drawing lives in vault3d.js, which only ever gets names and connections, never a secret.
// Styles are set through classes or element.style, which the security policy allows.

const SVG = "http://www.w3.org/2000/svg";
function svg(tag, attrs = {}) {
  const node = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  return node;
}

function icon(path) {
  const image = svg("svg", { viewBox: "0 0 24 24", "aria-hidden": "true" });
  image.append(svg("path", { d: path }));
  return image;
}

function iconButton(label, path, action) {
  const b = button("", action, "icon");
  b.append(icon(path));
  b.title = label;
  b.setAttribute("aria-label", label);
  return b;
}

const KIND_IN_SPACE = { SecretKey: "key", Password: "password", Card: "card", Note: "note" };
const MASK = "••••••••";
// More than this would be unreadable and slow. Everything else stays in the list.
const MAX_KEYS = 12, MAX_SEALED = 12, MAX_SITES = 10;

let selected = null; // node id, kept while moving between screens
let board = null; // made once, so the 3D space is not rebuilt at every change

// --- motion: follows Windows until the user picks something here ---

const calmWindows = window.matchMedia("(prefers-reduced-motion: reduce)");
const motionChoice = () => localStorage.getItem("motion");
const isCalm = () => motionChoice() ? motionChoice() === "off" : calmWindows.matches;
function applyMotion() {
  document.body.classList.toggle("calm", isCalm());
  board?.eng?.setReduced(isCalm());
  board?.showMotionHint();
  nameMotion();
}
function setMotion(on) {
  localStorage.setItem("motion", on ? "on" : "off");
  applyMotion();
}
calmWindows.addEventListener("change", applyMotion);

// --- from stored items to objects and lines ---

function buildGraph(items, tools) {
  const nodes = [{ id: "hub", kind: "core", name: T.hub }];
  const wires = [];
  for (const t of tools) {
    nodes.push({ id: "tool:" + t.name, kind: "tool", name: t.name, tool: t });
    if (t.connected) wires.push({ a: "tool:" + t.name, b: "hub" });
  }

  const keep = (list, max) => {
    const shown = list.slice(0, max);
    const wanted = list.find(i => i.id === selected);
    if (wanted && !shown.includes(wanted)) shown[max - 1] = wanted;
    return shown;
  };
  const keys = keep(items.filter(i => i.kind === "SecretKey").sort((a, b) => b.ai_allowed - a.ai_allowed), MAX_KEYS);
  const sites = [];
  for (const k of keys) {
    nodes.push({ id: k.id, kind: "key", name: k.name, item: k });
    if (!k.ai_allowed) continue;
    wires.push({ a: "hub", b: k.id });
    for (const host of k.allowed_domains) {
      if (!sites.includes(host)) {
        if (sites.length >= MAX_SITES) continue;
        sites.push(host);
      }
      wires.push({ a: k.id, b: "site:" + host });
    }
  }
  for (const host of sites) nodes.push({ id: "site:" + host, kind: "site", name: host });

  const sealed = items.filter(i => i.kind !== "SecretKey");
  const shown = keep(sealed, MAX_SEALED);
  for (const i of shown) nodes.push({ id: i.id, kind: KIND_IN_SPACE[i.kind], name: i.name, item: i });
  return { nodes, wires, hidden: sealed.length - shown.length, shownKeys: keys.length };
}

// --- changing who may use a key ---

async function reach(item, domains) {
  const widens = domains.some(d => !item.allowed_domains.includes(d)) || (!item.ai_allowed && domains.length > 0);
  if (widens && !await confirmItIsYou()) return;
  await call("set_reach", { id: item.id, domains });
  await home();
}

async function askWebsite(item) {
  const site = await modal((box, close) => {
    const input = field(T.aiDomains, { placeholder: T.aiDomainsHint });
    const ok = button(T.allow, () => close(input.input.value.trim()), "main");
    input.input.addEventListener("keydown", e => { if (e.key === "Enter") ok.click(); });
    box.append(el("h1", { textContent: T.whichSite(item.name) }), ...input.nodes, row(ok, button(T.cancel, () => close(""))));
  });
  if (site) await reach(item, [...item.allowed_domains, site]);
}

async function join(from, to) {
  const a = board.byId.get(from), b = board.byId.get(to);
  if (a.kind === "tool") {
    await call("set_connected", { connected: true, name: a.name });
    await home();
    board.say(T.toolsConnected);
  } else if (a.kind === "core") {
    await askWebsite(b.item);
  } else {
    await reach(a.item, [...a.item.allowed_domains, b.name]);
  }
}

function whyNot(reason, from, over) {
  if (reason === "sealed") return T.neverAi;
  if (reason !== "pair") return T.letGo;
  if (from === "tool") return T.toolToHub;
  if (from === "core" && over === "site") return T.keyFirst;
  return T.wireHow;
}

// --- the board, made once ---

function makeBoard() {
  const canvas = el("canvas", { ariaHidden: "true" });
  const labels = el("div", { className: "labels", ariaHidden: "true" });
  const search = field(T.search, { type: "search", placeholder: T.search });
  const list = el("div", { className: "list" });
  const side = el("section", { className: "side glass", ariaLabel: T.allItems }, ...search.nodes, list);
  const panel = el("section", { className: "panel glass", ariaLabel: T.details, hidden: true });
  const state = el("span", { className: "state" });
  const power = el("div");
  const top = el("div", { className: "top" }, state, power);
  const message = el("p", { className: "message", role: "status" });
  const hint = el("p", { className: "hint", hidden: true });
  const more = el("p", { className: "more", hidden: true });
  const empty = el("div", { className: "empty", hidden: true }, el("h2", { textContent: T.emptyTitle }), p(T.emptyText, "soft"));
  const flat = {};
  for (const [mode, label] of [["3d", "3D"], ["2d", "2D"]]) flat[mode] = button(label, () => b.setMode(mode, true));
  const bar = el("div", { className: "bar glass", role: "toolbar", ariaLabel: T.view },
    iconButton(T.zoomOut, "M5 12h14", () => b.eng?.zoom(1.25)),
    iconButton(T.zoomIn, "M12 5v14M5 12h14", () => b.eng?.zoom(0.8)),
    iconButton(T.fit, "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5", () => b.eng?.fit(true)),
    iconButton(T.tidy, "M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z", () => { b.eng?.tidy(); b.remember(); }),
    el("div", { className: "switch" }, flat["3d"], flat["2d"]),
    button(T.add, () => form(null, "SecretKey"), "main"));
  const bottom = el("div", { className: "bottom" }, message, hint, bar);
  const skip = button(T.skipIntro, () => b.eng?.skip(), "skip");
  const root = el("div", { className: "board" }, canvas, labels, side, panel, top, more, empty, bottom);

  const b = {
    root, canvas, labels, search, list, side, panel, state, power, more, empty, bar,
    eng: null, nodes: [], wires: [], byId: new Map(), items: [], ai: null, mode: "3d", places: {}, seen: null,

    say(text) {
      message.textContent = text;
      clearTimeout(b.sayTimer);
      b.sayTimer = setTimeout(() => { message.textContent = ""; }, 5000);
    },

    // Windows asks for less motion: say so once, instead of looking broken.
    showMotionHint() {
      hint.hidden = !!motionChoice() || !calmWindows.matches || !b.eng;
      if (!hint.hidden && !hint.childNodes.length) {
        hint.append(T.motionHint, " ", button(T.motionOn, () => setMotion(true)), button(T.motionKeep, () => setMotion(false)));
      }
    },

    remember() {
      clearTimeout(b.saveTimer);
      b.saveTimer = setTimeout(() => {
        // Keep the places of things that are not on show right now.
        const now = b.eng ? b.eng.places() : {};
        for (const n of b.nodes) delete b.places[n.id];
        Object.assign(b.places, now);
        call("layout_save", { layout: JSON.stringify({ v: 3, places: b.places, mode: b.mode }) }).catch(() => {});
      }, 500);
    },

    setMode(mode, save) {
      b.mode = mode;
      for (const [m, one] of Object.entries(flat)) one.setAttribute("aria-pressed", m === mode);
      b.eng?.setMode(mode);
      if (save) b.remember();
    },

    // Tell the 3D space which part of the window is free.
    arrange() {
      if (!b.eng || !root.isConnected) return;
      const rail = document.querySelector("header");
      const glass = [rail, side, panel, bar].filter(g => g.offsetWidth);
      b.eng.bind(labels, glass);
      const left = side.offsetWidth ? side : rail;
      const right = panel.offsetWidth ? window.innerWidth - panel.getBoundingClientRect().left : 0;
      const at = [Math.round(left.getBoundingClientRect().right) + 8, Math.round(right) + 8].join();
      if (at === b.insets) return;
      b.insets = at;
      const [l, r] = at.split(",").map(Number);
      root.style.setProperty("--l", l + "px");
      root.style.setProperty("--r", r + "px");
      b.eng.setInsets({ l, r, t: 64, b: 116 });
    },

    // Nothing private stays behind when another screen opens.
    leave() { panel.replaceChildren(); }
  };

  search.input.addEventListener("input", fillList);
  root.addEventListener("keydown", e => {
    if (e.key === "Escape" && selected) { const back = selected; select(null); list.querySelector(`[data-id="${CSS.escape(back)}"]`)?.focus(); }
  });
  window.addEventListener("resize", () => b.arrange());

  try {
    const calm = isCalm();
    b.eng = Vault3D.create(canvas, {
      reduced: calm,
      onSelect: select,
      onConnect: (from, to) => join(from, to).catch(fail),
      onReject: (reason, from, over) => b.say(whyNot(reason, from, over)),
      onMoved: () => b.remember(),
      onBooted: () => skip.remove(),
      onPhase: (phase, ids) => {
        const [tool, , key, site] = ids.map(id => b.byId.get(id)?.name ?? "");
        b.say(T.example + T.phases(tool, key, site)[phase]);
      }
    });
    if (!calm) root.append(skip);
  } catch {
    canvas.hidden = true;
    root.append(el("p", { className: "nogl", textContent: T.noGraphics }));
  }
  return b;
}

// --- list ---

function pickRow(id, name, note) {
  const one = el("button", { type: "button", className: id === selected ? "on" : "" },
    el("span", { textContent: name }), el("small", { textContent: note }));
  one.dataset.id = id;
  one.setAttribute("aria-pressed", id === selected);
  one.addEventListener("click", () => select(id));
  one.addEventListener("dblclick", () => board.eng?.fly(id));
  for (const [event, on] of [["focus", id], ["blur", null], ["mouseenter", id], ["mouseleave", null]]) {
    one.addEventListener(event, () => board.eng?.focusItem(on));
  }
  return one;
}

function fillList() {
  const b = board;
  const q = b.search.input.value.trim().toLowerCase();
  const focused = b.list.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  const has = (...texts) => texts.some(t => (t ?? "").toLowerCase().includes(q));
  const on = b.ai.enabled;
  const group = (title, rows) => rows.length ? [el("h3", { textContent: title }), ...rows] : [];
  const ofKind = kind => b.nodes.filter(n => n.kind === kind && has(n.name));
  const stored = kind => b.items.filter(i => i.kind === kind && has(i.name, i.username, i.url));
  const rows = [
    ...group(T.vault, ofKind("core").map(n => pickRow(n.id, n.name, on ? T.on : T.stopped))),
    ...group(T.aiTools, ofKind("tool").map(n => pickRow(n.id, n.name, n.tool.connected ? "" : T.notConnected))),
    ...group(T.kinds.SecretKey, stored("SecretKey").map(i => pickRow(i.id, i.name, !i.ai_allowed ? T.noAi : on ? T.aiCan : T.aiStopped))),
    ...group(T.websites, ofKind("site").map(n => pickRow(n.id, n.name, ""))),
    ...["Password", "Card", "Note"].flatMap(kind => group(T.kinds[kind], stored(kind).map(i => pickRow(i.id, i.name, T.sealed))))
  ];
  b.list.replaceChildren(...(rows.length ? rows : [p(T.noMatch, "soft")]));
  if (focused) b.list.querySelector(`[data-id="${CSS.escape(focused)}"]`)?.focus();
}

// --- side panel ---

const link = (text, verb, action) => el("div", { className: "link" }, el("span", { textContent: text }), button(verb, action));
const cut = (text, action) => link(text, T.cut, action);

function history() {
  return [el("h3", { textContent: T.happened }), ...(board.ai.log.length
    ? board.ai.log.slice(0, 12).map(([at, line]) => el("div", { className: "entry" },
      el("small", { textContent: new Date(at * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) }),
      el("span", { textContent: line })))
    : [p(T.quiet, "soft")])];
}

function details(n) {
  const b = board;
  if (n.kind === "key") {
    const item = n.item;
    const out = [card(item, home), p(item.ai_allowed ? T.keyHelp : T.keyOff, "soft")];
    if (item.ai_allowed) {
      out.push(el("h3", { textContent: T.usedThrough }), cut(T.hub, () => reach(item, [])),
        el("h3", { textContent: T.travels }),
        ...item.allowed_domains.map(d => cut(d, () => reach(item, item.allowed_domains.filter(x => x !== d)))));
    }
    const others = b.nodes.filter(o => o.kind === "site" && !item.allowed_domains.includes(o.name));
    out.push(el("h3", { textContent: T.allowSite }),
      ...others.map(o => link(o.name, T.connect, () => reach(item, [...item.allowed_domains, o.name]))),
      row(button(T.otherSite, () => askWebsite(item))));
    return out;
  }
  if (n.item) return [card(n.item, home), p(T.neverAi, "soft")];
  if (n.kind === "site") {
    const from = b.wires.filter(w => w.b === n.id).map(w => b.byId.get(w.a));
    return [p(T.siteHelp, "soft"), el("h3", { textContent: T.accepts }),
      ...from.map(k => cut(k.name, () => reach(k.item, k.item.allowed_domains.filter(x => x !== n.name))))];
  }
  if (n.kind === "tool") {
    return [p(T.toolHelp, "soft"), p(n.tool.connected ? T.connected : T.notConnected),
      row(button(n.tool.connected ? T.turnToolOff : T.connect, async () => {
        await call("set_connected", { connected: !n.tool.connected, name: n.name });
        await home();
        board.say(T.toolsConnected);
      }), button(T.manageTools, aiScreen))];
  }
  return [p(b.ai.enabled ? T.aiText : T.aiStoppedText, "soft"), ...history()];
}

function showPanel() {
  const b = board, n = b.byId.get(selected);
  b.panel.hidden = !n;
  b.root.classList.toggle("picked", !!n);
  if (!n) return b.panel.replaceChildren();
  const kind = n.item ? T.one[n.item.kind] : { core: T.vault, tool: T.aiTool, site: T.website }[n.kind];
  const route = b.ai.enabled && b.eng?.routes().find(r => n.kind === "core" || r.includes(n.id));
  b.panel.replaceChildren(
    el("div", { className: "head" },
      el("div", {}, el("small", { textContent: kind }), el("h2", { textContent: n.name })),
      iconButton(T.close, "M6 6l12 12M18 6L6 18", () => select(null))),
    ...details(n),
    ...(route ? [row(button(T.showHow, () => { b.eng.pulse(...route, true); }))] : []),
    errorLine());
}

function select(id) {
  const b = board;
  const outside = id && !b.byId.has(id); // in the list, but not on show in the space
  selected = id;
  if (outside) drawSpace();
  for (const one of b.list.querySelectorAll("button")) {
    one.classList.toggle("on", one.dataset.id === id);
    one.setAttribute("aria-pressed", one.dataset.id === id);
  }
  showPanel();
  b.eng?.select(id);
  b.arrange();
}

// --- the space ---

function drawSpace() {
  const b = board;
  const graph = buildGraph(b.items, b.tools);
  b.nodes = graph.nodes;
  b.wires = graph.wires;
  const allKeys = b.items.filter(i => i.kind === "SecretKey").length;
  b.more.hidden = graph.shownKeys === allKeys;
  b.more.textContent = T.moreKeys(graph.shownKeys, allKeys);
  b.byId = new Map(graph.nodes.map(n => [n.id, n]));
  const label = (id, text) => {
    const one = el("span", { textContent: text });
    one.dataset.nid = id;
    return one;
  };
  const old = new Map([...b.labels.querySelectorAll("[data-nid]")].map(e => [e.dataset.nid, e]));
  const spans = graph.nodes.map(n => {
    const text = n.kind === "core" && !b.ai.enabled ? T.hubStopped : n.name;
    const one = old.get(n.id) ?? label(n.id, text);
    one.textContent = text;
    one.classList.toggle("core", n.kind === "core");
    return one;
  });
  const deck = b.labels.querySelector("[data-deck]") ?? el("span", { className: "deck" });
  deck.dataset.deck = "1";
  deck.textContent = T.sealedLayer + (graph.hidden ? " " + T.moreInList(graph.hidden) : "");
  b.labels.replaceChildren(...spans, deck);
  b.eng?.setData(graph.nodes.map(n => ({ id: n.id, kind: n.kind, name: n.name, masked: n.item ? MASK : "", keep: b.places[n.id] })), graph.wires);
  b.eng?.setAI(b.ai.enabled);
}

// A key was really used: show it, with the names from the activity log.
function showUse(line) {
  const used = /^(.+?) used (.+) for \S+ (\S+)\.$/.exec(line);
  if (!used) return;
  const [, client, names, host] = used;
  const plain = s => s.toLowerCase().replace(/[^a-z0-9]/g, "");
  const tool = board.nodes.find(n => n.kind === "tool" && plain(client).startsWith(plain(n.name)));
  const key = board.nodes.find(n => n.kind === "key" && names.split(", ").includes(n.name));
  board.say(T.usedNow(tool?.name ?? client, names, host));
  // The stored website may be the whole site, such as openai.com for api.openai.com.
  const site = board.nodes.find(n => n.kind === "site" && (host === n.name || host.endsWith("." + n.name)));
  if (key && site) board.eng?.pulse(tool?.id ?? "", key.id, site.id, false);
}

const lineId = entry => entry ? entry.join() : "";
async function watchActivity() {
  const b = board;
  if (current !== "home" || !b?.ai || document.hidden || document.querySelector(".overlay")) return;
  const state = await call("ai_state");
  if (current !== "home") return;
  if (state.enabled !== b.ai.enabled) return home(true); // switched somewhere else
  const newest = lineId(state.log[0]);
  if (newest === b.seen) return;
  b.seen = newest;
  b.ai = state;
  if (selected === "hub") showPanel();
  if (state.log.length) showUse(state.log[0][1]);
}
setInterval(() => watchActivity().catch(() => {}), 2000);

async function home(background) {
  const [items, tools, state, stored] = await Promise.all([
    call("items", { trash: false }), call("connections"), call("ai_state"), call("layout_get")
  ]);
  // A background refresh must not disturb a drag or a question.
  if (background === true && (current !== "home" || document.querySelector(".overlay") || board?.eng?.busy())) return;

  const first = !board;
  if (first) board = makeBoard();
  const b = board;
  if (first) {
    let layout = {};
    try { layout = JSON.parse(stored) || {}; } catch {}
    b.places = layout.v === 3 && layout.places ? layout.places : {};
    b.mode = layout.mode === "2d" ? "2d" : "3d";
  }
  Object.assign(b, { items, tools, ai: state });
  if (selected && !items.some(i => i.id === selected) && !buildGraph(items, tools).nodes.some(n => n.id === selected)) selected = null;

  // Staying on this screen keeps the keyboard where it is.
  if (current !== "home" || !b.root.isConnected) screen("home", b.root);
  b.state.textContent = state.enabled ? T.aiOn : T.aiOff;
  b.power.replaceChildren(state.enabled
    ? button(T.stopAll, async () => { await call("set_ai", { enabled: false, commands: false }); await home(); b.say(T.allStopped); }, "stop")
    : button(T.turnOn, async () => {
      if (!await confirmItIsYou()) return;
      await call("set_ai", { enabled: true, commands: false });
      await home();
      b.say(T.turnedOn);
    }, "main"));
  b.empty.hidden = items.length > 0;
  drawSpace();
  fillList();
  b.setMode(b.mode);
  showPanel();
  b.eng?.select(selected);
  b.arrange();
  b.showMotionHint();
  const newest = lineId(state.log[0]);
  if (b.seen !== null && newest !== b.seen && state.log.length) showUse(state.log[0][1]);
  b.seen = newest;
}
