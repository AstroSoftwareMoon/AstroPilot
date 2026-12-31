import { icon, MARK } from "./icons.js";
import { t, setLang, getLang, loc, esc } from "./i18n.js";

const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);
const listen = (ev, cb) => T.event.listen(ev, cb);
const openUrl = (u) => (T.opener ? T.opener.openUrl(u) : window.open(u, "_blank"));

const $ = (s, r = document) => r.querySelector(s);
let S = null; // snapshot from Rust
let page = "pilot";
let run = { status: "idle", step: 0, lines: [], outcome: null, summary: "" };
let confirmReq = null;
let confirmTimer = null;
let instantTimer = null;
let forceUpdateBanner = false;

const MODES = [
  ["dry-run", "mode_dry", "eye"],
  ["background", "mode_bg", "layers"],
  ["drive", "mode_drive", "pointer"],
  ["guide", "mode_guide", "compass"],
];
const SUGG = {
  en: ["scroll down", "next tab", "open github.com/trending", "search for Jev in the directory", "how do I turn on dark mode?"],
  es: ["baja un poco", "siguiente pestaña", "abre github.com/trending", "busca a Jev en el directorio", "¿cómo activo el modo oscuro?"],
};

/* ---------- boot ---------- */
async function refresh() {
  S = await invoke("get_state");
  setLang(S.config.lang || S.lang);
  document.documentElement.classList.toggle("light", localStorage.getItem("ap-theme") === "light");
}

function toast(msg, kind = "") {
  const d = document.createElement("div");
  d.className = `toast glass ${kind}`;
  d.innerHTML = esc(msg);
  document.body.appendChild(d);
  setTimeout(() => d.remove(), 3800);
}

function shell() {
  const nav = (id, key, ic) => `<div class="nav ${page === id ? "active" : ""}" data-page="${id}">${icon(ic)}<span>${t(key)}</span>${id === "about" && hasUpdate() ? `<span class="chip chip-cyan badge">v${esc(S.update.version)}</span>` : ""}</div>`;
  $("#app").innerHTML = `
  <aside class="side">
    <div class="brand">${MARK}<div><b>Astro</b><span>Pilot</span></div></div>
    ${nav("pilot", "nav_pilot", "home")}
    <div class="nav-sec">${t("sec_use")}</div>
    ${nav("history", "nav_history", "history")}
    ${nav("routines", "nav_routines", "zap")}
    <div class="nav-sec">${t("sec_setup")}</div>
    ${nav("models", "nav_models", "cpu")}
    ${nav("settings", "nav_settings", "settings")}
    ${nav("about", "nav_about", "info")}
    <div class="side-foot glass">
      <div style="font-weight:600">${esc(modelLabel())}</div>
      <div class="muted mono" style="font-size:12px;margin-top:2px">v${esc(S.version)} · ${esc(S.platform)}</div>
      <div class="chips"><span class="chip chip-accent">${t("made_rust")}</span><span class="chip ${S.config.mode === "drive" ? "chip-warn" : "chip-cyan"}">${t(modeKey(S.config.mode))}</span></div>
    </div>
  </aside>
  <main class="main"><div id="banner"></div><div id="page"></div></main>`;
  document.querySelectorAll(".nav").forEach((n) => n.addEventListener("click", () => go(n.dataset.page)));
  renderBanner();
  renderPage();
}

function go(p) {
  page = p;
  shell();
}

const modeKey = (m) => ({ "dry-run": "mode_dry", background: "mode_bg", drive: "mode_drive", guide: "mode_guide" }[m] || "mode_dry");
function modelLabel() {
  const p = S.config.provider || "demo";
  return p === "demo" || p.startsWith("demo") ? "Demo" : p;
}
function destLabel() {
  if ((S.config.provider || "").startsWith("demo")) return t("offline");
  return S.destination === "this-computer" ? t("local") : S.destination;
}
const hasUpdate = () => S.update && (forceUpdateBanner || S.update.version !== S.skipped_version);

/* ---------- update banner ---------- */
function pickAsset(r) {
  const os = S.platform.toLowerCase();
  const prefs = os.startsWith("win") ? ["-setup.exe", ".msi"] : os.startsWith("mac") ? [".dmg"] : [".appimage", ".deb", ".rpm"];
  for (const p of prefs) {
    const a = (r.assets || []).find((a) => a.name.toLowerCase().includes(p) && !a.name.endsWith(".sig"));
    if (a) return a.url;
  }
  return r.url;
}
function renderBanner() {
  const b = $("#banner");
  if (!b) return;
  if (!hasUpdate()) return (b.innerHTML = "");
  const r = S.update;
  const date = r.published_at ? new Date(r.published_at).toLocaleDateString(getLang()) : "";
  b.innerHTML = `<div class="banner">${icon("download")}
    <div class="txt"><b>${esc(t("upd_title", { v: "v" + r.version }))}</b><small>${esc(t("upd_sub", { c: "v" + S.version, d: date }))}</small></div>
    <button class="btn btn-ghost btn-sm" id="upd-skip">${t("upd_later")}</button>
    <button class="btn btn-ghost btn-sm" id="upd-notes">${t("upd_notes")}</button>
    <button class="btn btn-primary btn-sm" id="upd-dl">${icon("download")}${t("upd_dl")}</button></div>`;
  $("#upd-dl").onclick = () => openUrl(pickAsset(r));
  $("#upd-notes").onclick = () => openUrl(r.url);
  $("#upd-skip").onclick = async () => {
    await invoke("skip_version", { version: r.version });
    forceUpdateBanner = false;
    S.skipped_version = r.version;
    shell();
  };
}

/* ---------- pages ---------- */
function renderPage() {
  const el = $("#page");
  el.innerHTML = `<div class="page">${{ pilot, history, routines, models, settings, about }[page]()}</div>`;
  ({ pilot: bindPilot, history: bindHistory, routines: bindRoutines, models: bindModels, settings: bindSettings, about: bindAbout }[page])();
}

function pilot() {
  const done = (S.history || []).filter((h) => h.outcome === "done").length;
  const hk = (S.config.hotkey || "").replace("CommandOrControl", S.platform === "macOS" ? "⌘" : "Ctrl");
  return `
  <div class="head"><div><h1>${t("hello")}</h1><p>${t("hello_sub")}</p></div>
    <div class="muted" style="font-size:13px;text-align:right">${t("hold")} <span class="kbd">${esc(hk)}</span> ${t("to_talk")} · ${t("tap_to_type")}<br><span class="kbd">Esc</span> <span class="kbd">Esc</span> ${t("esc_twice")}</div></div>
  <div class="glass ask">
    <button class="mic" id="mic" title="Push to talk">${icon("mic")}</button>
    <input id="q" autocomplete="off" spellcheck="false" placeholder="${esc(t("ask_ph"))}">
    ${run.status === "running" ? `<button class="btn btn-danger" id="stop">${icon("stop")}${t("stop")}</button>` : `<button class="btn btn-primary" id="go">${t("run")}${icon("go")}</button>`}
  </div>
  <div class="ask-meta">
    <div class="seg" id="modes">${MODES.map(([m, k, ic]) => `<button data-mode="${m}" class="${S.config.mode === m ? "on" : ""}" title="${esc(t(k + "_d"))}">${icon(ic)}${t(k)}</button>`).join("")}</div>
    <span class="instant hidden" id="instant">${icon("bolt")}<span></span></span>
    <span class="muted" style="font-size:12.5px">${esc(t(modeKey(S.config.mode) + "_d"))}</span>
  </div>
  <div class="sugg">${(SUGG[getLang()] || SUGG.en).map((s) => `<button class="chip chip-accent" data-s="${esc(s)}">${esc(s)}</button>`).join("")}</div>
  <div class="grid4" style="margin-top:22px">
    ${stat(t("st_model"), "cpu", modelLabel(), `${t("sends_to")} ${destLabel()}`)}
    ${stat(t("st_mode"), modeIcon(), t(modeKey(S.config.mode)), t(modeKey(S.config.mode) + "_d"))}
    ${stat(t("st_safety"), "shield", S.config.confirmations ? t("st_safety_v") : "—", S.config.confirmations ? t("st_safety_s") : t("st_safety_off"))}
    ${stat(t("st_tasks"), "check", String(done), `${(S.routines || []).length} ${t("nav_routines").toLowerCase()}`)}
  </div>
  <div class="glass run" id="run">${runCard()}</div>`;
}
const modeIcon = () => (MODES.find((m) => m[0] === S.config.mode) || MODES[0])[2];
const stat = (title, ic, v, s) => `<div class="glass stat"><div class="t"><span>${esc(title)}</span>${icon(ic)}</div><div class="v">${esc(v)}</div><div class="s">${esc(s)}</div></div>`;

function runCard() {
  const label = {
    idle: t("idle"), running: run.step ? `${t("thinking")} ${run.step}` : t("working"),
    done: t("done"), planned: t("planned"), stopped: t("stopped"), declined: t("declined"), refused: t("refused"), step_limit: t("step_limit"), failed: t("failed"),
  }[run.status] || run.status;
  const chip = run.status === "running" ? "chip-cyan" : ["done", "planned"].includes(run.status) ? "chip-ok" : run.status === "idle" ? "chip-accent" : "chip-warn";
  const lines = run.lines.length
    ? run.lines.map((l) => `<div class="ln ${l.k}"><span class="ic">${l.i}</span><span><span class="${l.code ? "code" : ""}">${esc(l.text)}</span>${l.why ? ` <span class="why">— ${esc(l.why)}</span>` : ""}</span><span class="muted mono" style="font-size:12px">${esc(l.ms ?? "")}</span></div>`).join("")
    : `<div class="empty">${t("nothing_yet")}</div>`;
  return `<div class="card-head"><h2>${run.status === "running" ? '<span class="status-dot busy"></span> ' : ""}${t("live")}</h2>
    <div style="display:flex;gap:8px;align-items:center">${run.summary ? `<span class="muted">${esc(run.summary)}</span>` : ""}<span class="chip ${chip}">${esc(label)}</span></div></div>
    <div class="lines" id="lines">${lines}</div>`;
}
function updateRun() {
  const r = $("#run");
  if (r) {
    r.innerHTML = runCard();
    const l = $("#lines");
    if (l) l.scrollTop = l.scrollHeight;
  }
}

function bindPilot() {
  const q = $("#q");
  q.focus();
  q.addEventListener("keydown", (e) => e.key === "Enter" && start(q.value));
  q.addEventListener("input", () => {
    clearTimeout(instantTimer);
    instantTimer = setTimeout(async () => {
      const lines = q.value.trim() ? await invoke("instant_preview", { text: q.value }) : null;
      const el = $("#instant");
      if (!el) return;
      el.classList.toggle("hidden", !lines);
      if (lines) el.querySelector("span").textContent = `${t("instant")}: ${lines.join(" · ")}`;
    }, 120);
  });
  $("#go")?.addEventListener("click", () => start(q.value));
  $("#stop")?.addEventListener("click", () => invoke("stop"));
  document.querySelectorAll("#modes button").forEach((b) =>
    b.addEventListener("click", async () => {
      const cfg = { ...S.config, mode: b.dataset.mode };
      if (cfg.mode === "drive" && !cfg.allow_drive && !(S.config.provider || "").startsWith("demo")) return go("settings"), toast(t("allow_drive_d"));
      await saveConfig(cfg, false);
      shell();
    }),
  );
  document.querySelectorAll(".sugg button").forEach((b) => b.addEventListener("click", () => ((q.value = b.dataset.s), q.dispatchEvent(new Event("input")), q.focus())));
  $("#mic").addEventListener("click", () => (recording ? stopRec() : startRec()));
}

async function start(text) {
  text = (text || "").trim();
  if (!text) return;
  run = { status: "running", step: 0, lines: [], outcome: null, summary: "" };
  if (page !== "pilot") go("pilot");
  else renderPage();
  try {
    await invoke("run_task", { text });
  } catch (e) {
    if (await consent(e, () => start(text))) {
      run.status = "idle";
      return renderPage();
    }
    run.status = "failed";
    run.lines.push({ k: "bad", i: "!", text: loc(String(e)) });
    renderPage();
  }
}

/* ---------- brain events ---------- */
function onBrain(ev) {
  const push = (k, i, text, extra = {}) => run.lines.push({ k, i, text, ...extra });
  switch (ev.type) {
    case "started": run = { status: "running", step: 0, lines: [], outcome: null, summary: "" }; break;
    case "instant": push("info", "⚡", ev.kind === "routine" ? `${t("instant")} · ${t("nav_routines")}` : t("instant")); break;
    case "thinking": run.step = ev.step; break;
    case "executed": push("ok", "✓", ev.raw, { code: true, ms: `${ev.ms} ms` }); break;
    case "shown": push("show", "○", ev.raw, { code: true }); break;
    case "refused": push("bad", "✗", ev.raw, { code: true, why: loc(ev.reason) }); break;
    case "invalid": push("info", "?", ev.raw, { code: true, why: ev.error }); break;
    case "ink": push("ink", "✎", ev.raw, { code: true }); break;
    case "say": push("say", "“", ev.text); speak(ev.text); break;
    case "note": push("info", "•", loc(ev.text)); break;
    case "error": push("bad", "!", loc(ev.message)); break;
    case "ask_confirm": showConfirm(ev.request); break;
    case "confirmed": hideConfirm(); break;
    case "finished":
      run.status = ev.outcome; run.summary = ev.summary; hideConfirm();
      if (ev.summary) speak(ev.summary);
      break;
  }
  if (page === "pilot") {
    if (ev.type === "started" || ev.type === "finished") renderPage();
    else updateRun();
  }
}

function speak(text) {
  if (!S.config.speak_replies || !window.speechSynthesis) return;
  const u = new SpeechSynthesisUtterance(text);
  u.lang = getLang() === "es" ? "es-ES" : "en-US";
  speechSynthesis.cancel();
  speechSynthesis.speak(u);
}

/* ---------- confirmation pill ---------- */
function showConfirm(req) {
  confirmReq = req;
  let left = req.timeout_s;
  const c = 2 * Math.PI * 16;
  const draw = () => {
    let el = $("#confirm");
    if (!el) {
      el = document.createElement("div");
      el.id = "confirm";
      el.className = "glass confirm";
      document.body.appendChild(el);
    }
    el.innerHTML = `<svg class="ring" viewBox="0 0 38 38"><circle cx="19" cy="19" r="16" stroke="rgb(255 255 255 / .12)"/><circle cx="19" cy="19" r="16" stroke="rgb(255 176 32)" stroke-dasharray="${c}" stroke-dashoffset="${c * (1 - left / req.timeout_s)}" transform="rotate(-90 19 19)" stroke-linecap="round"/><text x="19" y="23.5" text-anchor="middle" fill="currentColor" font-size="12" font-weight="600">${left}</text></svg>
      <div class="txt"><b>${esc(req.line)}</b><small>${t("confirm_q")} · ${esc(loc(req.reason))}</small></div>
      <button class="btn btn-ghost btn-sm" id="c-no">${t("cancel")}</button><button class="btn btn-primary btn-sm" id="c-yes">${icon("check")}${t("allow")}</button>`;
    $("#c-no").onclick = () => answer(false);
    $("#c-yes").onclick = () => answer(true);
  };
  draw();
  clearInterval(confirmTimer);
  confirmTimer = setInterval(() => {
    left -= 1;
    if (left <= 0) return answer(false);
    draw();
  }, 1000);
}
function answer(yes) {
  if (confirmReq) invoke("answer_confirm", { id: confirmReq.id, yes });
  hideConfirm();
}
function hideConfirm() {
  clearInterval(confirmTimer);
  confirmReq = null;
  $("#confirm")?.remove();
}

/* ---------- voice ---------- */
let recording = false;
async function startRec() {
  try {
    await invoke("mic_start");
    recording = true;
    $("#mic")?.classList.add("rec");
  } catch (e) {
    if (!(await consent(e, startRec))) toast(loc(String(e)));
  }
}
async function stopRec() {
  recording = false;
  $("#mic")?.classList.remove("rec");
  try {
    const text = await invoke("mic_stop");
    if (text) {
      toast(`${t("heard")}: ${text}`);
      start(text);
    }
  } catch (e) { toast(loc(String(e))); }
}

/* ---------- consent: who gets the screen, asked once ---------- */
async function consent(error, retry) {
  const m = String(error).match(/^consent:(.*)$/);
  if (!m) return false;
  const to = m[1].split("|");
  const bg = document.createElement("div");
  bg.className = "modal-bg";
  bg.innerHTML = `<div class="glass modal"><h2>${icon("lock")} ${t("share_title")}</h2><p class="lead">${esc(t("share_lead", { to: to.map(loc).join(", ") }))}</p>
    <div class="notice"><div>• ${t("share_1")}</div><div>• ${t("share_2")}</div><div>• ${t("share_3")}</div></div>
    <p class="muted" style="font-size:13px">${t("share_4")}</p>
    <div class="modal-foot"><button class="btn btn-ghost" id="cn">${t("cancel")}</button><button class="btn btn-primary" id="cy">${icon("check")}${t("agree")}</button></div></div>`;
  document.body.appendChild(bg);
  $("#cn", bg).onclick = () => bg.remove();
  $("#cy", bg).onclick = async () => { await invoke("agree_to_share", { to }); bg.remove(); await refresh(); retry(); };
  return true;
}

/* ---------- history ---------- */
const outcomeChip = (o) => {
  const k = { done: "chip-ok", planned: "chip-cyan", failed: "chip-bad", refused: "chip-bad" }[o] || "chip-warn";
  return `<span class="chip ${k}">${esc(t("o_" + o))}</span>`;
};
function history() {
  const h = S.history || [];
  return `<div class="head"><div><h1>${t("hist_title")}</h1><p>${t("hist_sub")}</p></div>${h.length ? `<button class="btn btn-ghost" id="clear">${icon("trash")}${t("clear")}</button>` : ""}</div>
  <div class="glass">${h.length ? h.map((x, i) => `<div class="row hist"><div><div style="font-weight:500">${esc(x.text)}</div><div class="muted mono" style="font-size:12px;margin-top:3px">${esc((x.lines || []).slice(0, 3).join("  ·  "))}${(x.lines || []).length > 3 ? " …" : ""}</div></div>
    <div class="muted">${new Date(Number(x.at) * 1000).toLocaleString(getLang(), { dateStyle: "short", timeStyle: "short" })}</div>
    <div>${outcomeChip(x.outcome)} <span class="muted" style="font-size:12px">${t(modeKey(x.mode))}</span></div>
    <div class="muted mono" style="font-size:12px">${(x.ms / 1000).toFixed(1)} s</div>
    <div style="display:flex;gap:6px"><button class="btn btn-ghost btn-sm" data-again="${i}">${icon("play")}</button>${(x.lines || []).length ? `<button class="btn btn-ghost btn-sm" data-save="${i}">${icon("save")}${t("save_routine")}</button>` : ""}</div></div>`).join("") : `<div class="empty">${t("hist_empty")}</div>`}</div>`;
}
function bindHistory() {
  $("#clear")?.addEventListener("click", async () => { await invoke("clear_history"); await refresh(); shell(); });
  document.querySelectorAll("[data-again]").forEach((b) => b.addEventListener("click", () => start(S.history[b.dataset.again].text)));
  document.querySelectorAll("[data-save]").forEach((b) => b.addEventListener("click", () => routineDialog(S.history[b.dataset.save])));
}
function routineDialog(item) {
  const bg = document.createElement("div");
  bg.className = "modal-bg";
  bg.innerHTML = `<div class="glass modal"><h2>${t("save_routine")}</h2><p class="lead mono" style="font-size:13px">${esc(item.lines.join("\n")).replaceAll("\n", "<br>")}</p>
    <label class="label">${t("rout_name")}</label><input class="input" id="rn" value="${esc(item.text)}">
    <label class="label" style="margin-top:14px">${t("rout_trig")}</label><input class="input" id="rt">
    <div class="modal-foot"><button class="btn btn-ghost" id="rc">${t("cancel")}</button><button class="btn btn-primary" id="rs">${icon("save")}${t("save")}</button></div></div>`;
  document.body.appendChild(bg);
  $("#rc", bg).onclick = () => bg.remove();
  $("#rs", bg).onclick = async () => {
    try {
      await invoke("save_routine", { name: $("#rn", bg).value, triggers: $("#rt", bg).value.split(",").map((s) => s.trim()).filter(Boolean), lines: item.lines });
      bg.remove(); toast(t("rout_saved")); await refresh(); shell();
    } catch (e) { toast(loc(String(e))); }
  };
}

/* ---------- routines ---------- */
function routines() {
  const r = S.routines || [];
  return `<div class="head"><div><h1>${t("rout_title")}</h1><p>${t("rout_sub")}</p></div></div>
  <div class="glass">${r.length ? r.map((x, i) => `<div class="row" style="grid-template-columns:1fr auto"><div><div style="font-weight:600">${icon("zap")} ${esc(x.name)} ${(x.triggers || []).map((tr) => `<span class="chip chip-accent">${esc(tr)}</span>`).join(" ")}</div>
    <div class="muted mono" style="font-size:12px;margin-top:6px">${esc(x.lines.join("  ·  "))}</div></div>
    <div style="display:flex;gap:6px"><button class="btn btn-primary btn-sm" data-run="${i}">${icon("play")}${t("run")}</button><button class="btn btn-ghost btn-sm" data-del="${i}">${icon("trash")}</button></div></div>`).join("") : `<div class="empty">${t("rout_empty")}</div>`}</div>`;
}
function bindRoutines() {
  document.querySelectorAll("[data-run]").forEach((b) => b.addEventListener("click", () => start(S.routines[b.dataset.run].name)));
  document.querySelectorAll("[data-del]").forEach((b) => b.addEventListener("click", async () => { await invoke("delete_routine", { name: S.routines[b.dataset.del].name }); await refresh(); shell(); }));
}

/* ---------- models ---------- */
function models() {
  const [vend, ...rest] = (S.config.provider || "demo").split(":");
  const model = rest.join(":");
  return `<div class="head"><div><h1>${t("models_title")}</h1><p>${t("models_sub")}</p></div></div>
  <div class="glass card"><div class="form">
    <div><label class="label">${t("planner")}</label><select class="input" id="pv">${S.vendors.map((v) => `<option value="${v.id}" ${v.id === vend ? "selected" : ""}>${esc(v.label)}</option>`).join("")}</select></div>
    <div><label class="label">&nbsp;</label><input class="input mono" id="pm" value="${esc(model)}" placeholder="${esc((S.vendors.find((v) => v.id === vend) || {}).default_model || "")}"></div>
    <div class="full"><label class="label">${t("fallbacks")}</label><textarea class="input mono" id="fb" rows="2" placeholder="openrouter:google/gemini-3.1-flash-lite&#10;ollama:qwen2.5vl:7b">${esc((S.config.fallbacks || []).join("\n"))}</textarea><div class="muted" style="font-size:12px;margin-top:6px">${t("fallbacks_d")}</div></div>
    <div><label class="label">${t("stt")}</label><input class="input mono" id="stt" value="${esc(S.config.stt)}"><div class="muted" style="font-size:12px;margin-top:6px">${t("stt_d")}</div></div>
    <div><label class="label">${t("stt_lang")}</label><input class="input mono" id="sttl" value="${esc(S.config.stt_language)}" placeholder="es"></div>
  </div><div style="margin-top:18px;display:flex;justify-content:flex-end;gap:8px;align-items:center"><span class="muted" id="mtestr" style="font-size:13px;flex:1"></span><button class="btn btn-ghost" id="mtest">${icon("bolt")}${t("test_model")}</button><button class="btn btn-primary" id="msave">${icon("save")}${t("save")}</button></div></div>
  <div class="glass" style="margin-top:18px">${S.vendors.filter((v) => v.id !== "demo").map((v) => `<div class="row vend"><div class="logo">${esc(v.label.slice(0, 2))}</div>
    <div><div style="font-weight:600">${esc(v.label)}</div><div class="muted mono" style="font-size:12px">${esc(v.id)}:${esc(v.default_model)}</div></div>
    <div>${v.key_env ? (v.key_saved ? `<span class="chip chip-ok">${icon("key")}${t("key_saved")}</span>` : `<span class="chip ${v.local ? "chip-cyan" : "chip-warn"}">${v.local ? t("key_none") : t("key_missing")}</span>`) : `<span class="chip chip-cyan">${t("key_none")}</span>`}</div>
    <div>${v.key_env ? `<input class="input input-sm" type="password" data-key="${v.id}" placeholder="${esc(t("paste_key"))} · ${esc(v.key_env)}">` : ""}</div>
    <div style="display:flex;gap:6px">${v.key_env ? `<button class="btn btn-ghost btn-sm" data-ksave="${v.id}">${t("save")}</button>${v.key_saved ? `<button class="btn btn-ghost btn-sm" data-kdel="${v.id}">${icon("trash")}</button>` : ""}` : ""}</div></div>`).join("")}</div>`;
}
function bindModels() {
  const save = async (notify) => {
    const v = $("#pv").value, m = $("#pm").value.trim();
    await saveConfig({ ...S.config, provider: m ? `${v}:${m}` : v, fallbacks: $("#fb").value.split("\n").map((s) => s.trim()).filter(Boolean), stt: $("#stt").value.trim(), stt_language: $("#sttl").value.trim() }, notify);
  };
  $("#msave").onclick = () => save(true);
  $("#mtest").onclick = async () => {
    const out = $("#mtestr");
    await save(false);
    out.textContent = t("testing");
    try { out.textContent = `✓ ${t("answers_in")} ${((await invoke("test_model")) / 1000).toFixed(1)} s`; out.style.color = "rgb(var(--ok))"; }
    catch (e) { out.textContent = loc(String(e)); out.style.color = "rgb(var(--bad))"; }
  };
  document.querySelectorAll("[data-ksave]").forEach((b) => b.addEventListener("click", async () => {
    const id = b.dataset.ksave;
    try { await invoke("save_key", { vendor: id, key: $(`[data-key="${id}"]`).value }); toast(t("saved")); await refresh(); shell(); } catch (e) { toast(loc(String(e))); }
  }));
  document.querySelectorAll("[data-kdel]").forEach((b) => b.addEventListener("click", async () => { await invoke("delete_key", { vendor: b.dataset.kdel }); await refresh(); shell(); }));
}

/* ---------- settings ---------- */
const tog = (id, on) => `<label class="tog"><input type="checkbox" id="${id}" ${on ? "checked" : ""}><span></span></label>`;
const sw = (id, on, title, desc) => `<div class="switch"><div><div>${title}</div>${desc ? `<div class="d">${desc}</div>` : ""}</div>${tog(id, on)}</div>`;
function settings() {
  const c = S.config;
  const notes = Object.entries(c.app_notes || {}).flatMap(([a, ns]) => ns.map((n) => `${a}: ${n}`)).join("\n");
  return `<div class="head"><div><h1>${t("set_title")}</h1><p>${t("set_sub")}</p></div><button class="btn btn-primary" id="ssave">${icon("save")}${t("save")}</button></div>
  <div class="grid2">
    <div class="glass card"><h2>${icon("globe")} ${t("lang")}</h2><p class="sub">English · Español</p>
      <div class="form"><div><label class="label">${t("lang")}</label><select class="input" id="lang"><option value="en" ${getLang() === "en" ? "selected" : ""}>English</option><option value="es" ${getLang() === "es" ? "selected" : ""}>Español</option></select></div>
      <div><label class="label">${t("theme")}</label><select class="input" id="theme"><option value="dark">${t("dark")}</option><option value="light" ${localStorage.getItem("ap-theme") === "light" ? "selected" : ""}>${t("light")}</option></select></div>
      <div class="full"><label class="label">${t("hotkey")}</label><input class="input mono" id="hotkey" value="${esc(c.hotkey)}"></div></div>
      ${sw("instant", c.instant_commands, t("instant_on"), t("instant_d"))}${sw("speak", c.speak_replies, t("speak"), t("speak_d"))}</div>
    <div class="glass card"><h2>${icon("shield")} ${t("safety")}</h2><p class="sub">${t("esc_twice")}</p>
      ${sw("confirm", c.confirmations, t("confirmations"), t("confirmations_d"))}${sw("drive", c.allow_drive, t("allow_drive"), t("allow_drive_d"))}
      <label class="label" style="margin-top:10px">${t("protected")}</label><input class="input" id="prot" value="${esc((c.protected_apps || []).join(", "))}">
      <label class="label" style="margin-top:12px">${t("allowed")}</label><input class="input" id="allowed" value="${esc((c.allowed_apps || []).join(", "))}"></div>
    <div class="glass card"><h2>${icon("clock")} ${t("limits")}</h2><p class="sub">&nbsp;</p><div class="form">
      <div><label class="label">${t("max_steps")}</label><input class="input" type="number" id="steps" value="${c.max_steps}"></div>
      <div><label class="label">${t("max_actions")}</label><input class="input" type="number" id="actions" value="${c.max_actions}"></div>
      <div><label class="label">${t("confirm_timeout")}</label><input class="input" type="number" id="ctime" value="${c.confirm_timeout_s}"></div>
      <div><label class="label">${t("frame_width")}</label><input class="input" type="number" id="fw" value="${c.frame_width}"></div></div>
      ${sw("logs", c.keep_logs, t("keep_logs"), S.data_dir)}</div>
    <div class="glass card"><h2>${icon("download")} ${t("updates")}</h2><p class="sub">github.com/AstroSoftwareMoon/AstroPilot</p>
      ${sw("upd", c.check_updates, t("check_updates"), "")}${sw("pre", c.include_prereleases, t("prereleases"), "")}
      <button class="btn btn-ghost" id="checknow" style="margin-top:10px">${icon("refresh")}${t("upd_check")}</button></div>
    <div class="glass card full" style="grid-column:1/-1"><h2>${icon("keyboard")} ${t("notes_title")}</h2><p class="sub">${t("notes_d")}</p>
      <textarea class="input" id="notes" rows="3" placeholder="Mail: Sign emails with 'Best, Sam'">${esc(notes)}</textarea></div>
  </div>`;
}
function bindSettings() {
  $("#theme").onchange = (e) => { localStorage.setItem("ap-theme", e.target.value); document.documentElement.classList.toggle("light", e.target.value === "light"); };
  $("#checknow").onclick = async () => {
    try { const r = await invoke("check_update", { force: true }); if (r) { forceUpdateBanner = true; await refresh(); shell(); } else toast(t("upd_none")); } catch (e) { toast(loc(String(e))); }
  };
  $("#ssave").onclick = async () => {
    const list = (id) => $(id).value.split(",").map((s) => s.trim()).filter(Boolean);
    const notes = {};
    $("#notes").value.split("\n").forEach((l) => { const i = l.indexOf(":"); if (i > 0) { const a = l.slice(0, i).trim(), n = l.slice(i + 1).trim(); if (a && n) (notes[a] ||= []).push(n); } });
    const cfg = { ...S.config, lang: $("#lang").value, hotkey: $("#hotkey").value.trim(), instant_commands: $("#instant").checked, speak_replies: $("#speak").checked,
      confirmations: $("#confirm").checked, allow_drive: $("#drive").checked, protected_apps: list("#prot"), allowed_apps: list("#allowed"),
      max_steps: +$("#steps").value || 12, max_actions: +$("#actions").value || 60, confirm_timeout_s: +$("#ctime").value || 30, frame_width: +$("#fw").value || 1280,
      keep_logs: $("#logs").checked, check_updates: $("#upd").checked, include_prereleases: $("#pre").checked, app_notes: notes };
    if (!cfg.allow_drive && cfg.mode === "drive") cfg.mode = "dry-run";
    await saveConfig(cfg);
    shell();
  };
}
async function saveConfig(cfg, notify = true) {
  try { await invoke("save_settings", { config: cfg }); await refresh(); if (notify) toast(t("saved")); } catch (e) { toast(loc(String(e))); }
}

/* ---------- about ---------- */
function about() {
  return `<div class="head"><div><h1>${t("about_title")}</h1><p>${t("about_lead")}</p></div></div>
  <div class="glass card" style="display:flex;gap:28px;align-items:center"><div style="width:96px;height:96px;flex:none">${MARK}</div>
    <div style="flex:1"><div style="font-size:30px"><b>Astro</b><span style="font-weight:300">Pilot</span> <span class="muted mono" style="font-size:16px">v${esc(S.version)}</span></div>
    <div style="display:flex;gap:8px;flex-wrap:wrap;margin-top:12px"><span class="chip chip-accent">🦀 ${t("made_rust")}</span><span class="chip chip-cyan">${t("open_source")}</span><span class="chip chip-ok">${t("bilingual")}</span><span class="chip chip-accent">${t("zero_tel")}</span></div></div>
    <div style="display:flex;flex-direction:column;gap:8px"><button class="btn btn-primary" id="chk">${icon("refresh")}${t("upd_check")}</button><button class="btn btn-ghost" id="gh">${icon("ext")}GitHub</button></div></div>`;
}
function bindAbout() {
  $("#gh").onclick = () => openUrl("https://github.com/AstroSoftwareMoon/AstroPilot");
  $("#chk").onclick = async () => {
    try { const r = await invoke("check_update", { force: true }); if (r) { forceUpdateBanner = true; await refresh(); shell(); } else toast(t("upd_none")); } catch (e) { toast(loc(String(e))); }
  };
}

/* ---------- onboarding ---------- */
let ob = 0;
function onboarding() {
  const bg = document.createElement("div");
  bg.className = "modal-bg";
  bg.id = "ob";
  document.body.appendChild(bg);
  drawOb();
}
function drawOb() {
  const bg = $("#ob");
  const steps = 5;
  const local = (S.config.provider || "demo").startsWith("demo") || S.destination === "this-computer";
  const body = [
    () => `<div style="width:64px;height:64px;margin-bottom:18px">${MARK}</div><h2>${t("ob_welcome")}</h2><p class="lead">${t("ob_welcome_p")}</p>
      <div class="choice"><button data-l="en" class="${getLang() === "en" ? "on" : ""}"><b>English</b><small>Talk or type, it clicks.</small></button><button data-l="es" class="${getLang() === "es" ? "on" : ""}"><b>Español</b><small>Habla o escribe, y hace clic.</small></button></div>`,
    () => `<h2>${t("ob_try")}</h2><p class="lead">${t("ob_try_p")}</p><button class="btn btn-primary" id="obdemo">${icon("play")}${t("ob_try_btn")}</button><div class="glass run" id="obrun" style="margin-top:18px">${runCard()}</div>`,
    () => `<h2>${t("ob_model")}</h2><p class="lead">${t("ob_model_p")}</p><div class="form"><div><label class="label">${t("planner")}</label><select class="input" id="obv">${S.vendors.map((v) => `<option value="${v.id}" ${(S.config.provider || "demo").split(":")[0] === v.id ? "selected" : ""}>${esc(v.label)}</option>`).join("")}</select></div>
      <div><label class="label">${t("paste_key")}</label><input class="input" type="password" id="obk" placeholder="sk-…"></div></div>`,
    () => `<h2>${t("ob_privacy")}</h2><p class="lead">${local ? t("ob_privacy_local") : t("ob_privacy_p", { dest: destLabel() })}</p><div class="notice">${icon("lock")} ${t("zero_tel")} · ${t("keep_logs")}</div>`,
    () => `<h2>${t("ob_safety")}</h2><p class="lead">${t("ob_safety_p")}</p><div class="notice"><span class="kbd">Esc</span> <span class="kbd">Esc</span> — ${t("esc_twice")}</div>`,
  ][ob]();
  bg.innerHTML = `<div class="glass modal"><div class="steps">${Array.from({ length: steps }, (_, i) => `<i class="${i <= ob ? "on" : ""}"></i>`).join("")}</div>${body}
    <div class="modal-foot"><button class="btn btn-ghost" id="obback">${ob ? t("back") : t("skip")}</button><button class="btn btn-primary" id="obnext">${ob === steps - 1 ? t("start") : t("next")}${icon("go")}</button></div></div>`;
  bg.querySelectorAll("[data-l]").forEach((b) => (b.onclick = async () => { await saveConfig({ ...S.config, lang: b.dataset.l }, false); shell(); drawOb(); }));
  $("#obdemo")?.addEventListener("click", async () => {
    await saveConfig({ ...S.config, provider: "demo" }, false);
    run = { status: "running", step: 0, lines: [], outcome: null, summary: "" };
    await invoke("run_task", { text: getLang() === "es" ? "busca Jev en el directorio" : "search for Jev in the directory" });
  });
  $("#obback").onclick = () => (ob ? (ob--, drawOb()) : finishOb());
  $("#obnext").onclick = async () => {
    if (ob === 2) {
      const v = $("#obv").value, k = $("#obk").value.trim();
      const vend = S.vendors.find((x) => x.id === v);
      if (k) try { await invoke("save_key", { vendor: v, key: k }); } catch (e) { return toast(loc(String(e))); }
      if (v !== (S.config.provider || "").split(":")[0]) await saveConfig({ ...S.config, provider: `${v}:${vend.default_model}` }, false);
      await refresh();
    }
    if (ob === steps - 1) return finishOb();
    ob++;
    drawOb();
  };
}
async function finishOb() {
  await invoke("finish_onboarding");
  $("#ob")?.remove();
  await refresh();
  run = { status: "idle", step: 0, lines: [], outcome: null, summary: "" };
  shell();
}

/* ---------- events ---------- */
async function main() {
  await refresh();
  shell();
  await listen("brain", (e) => { onBrain(e.payload); if ($("#ob") && ob === 1) { const r = $("#obrun"); if (r) r.innerHTML = runCard(); } });
  await listen("history-changed", async () => { await refresh(); if (page !== "pilot") renderPage(); });
  await listen("update-available", async () => { forceUpdateBanner = true; await refresh(); shell(); });
  await listen("update-checked", (e) => !e.payload && toast(t("upd_none")));
  await listen("watchdog", (e) => toast(e.payload === "stop" ? t("watch_stop") : t("watch_take")));
  await listen("voice-failed", async (e) => {
    if (page !== "pilot") go("pilot");
    if (!(await consent(e.payload, () => {}))) toast(loc(e.payload));
  });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && run.status === "running") invoke("stop"); });
  if (!S.onboarded) onboarding();
}
main();
