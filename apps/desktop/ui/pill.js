// The floating pill: what AstroPilot hears and does while you stay in your
// own app, a Stop button, and the yes/no questions. It never takes the focus.
import { icon, MARK } from "./icons.js";
import { t, setLang, loc, esc } from "./i18n.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const el = document.getElementById("pill");
let clock = null;

function draw(kind, ico, title, sub, buttons = "") {
  el.className = `pill ${kind}`;
  el.innerHTML = `<div class="ico">${ico}</div><div class="txt"><b>${esc(title)}</b><small>${esc(sub)}</small></div>${buttons}`;
}
const stopBtn = () => `<button class="btn btn-danger btn-sm" id="stop">${icon("stop")}${t("stop")}</button>`;
const openBtn = () => `<button class="btn btn-ghost btn-sm" id="open">${icon("ext")}${t("open")}</button>`;
function bind() {
  const on = (id, f) => { const b = document.getElementById(id); if (b) b.onclick = f; };
  on("stop", () => invoke("stop"));
  on("open", () => invoke("open_main"));
}
function busy(title, sub) {
  clearInterval(clock);
  draw("busy", MARK, title, sub, stopBtn());
  bind();
}

let task = "";
function ask(req) {
  let left = req.timeout_s;
  const c = 2 * Math.PI * 16;
  const answer = (yes) => { clearInterval(clock); busy(task, t("working")); invoke("answer_confirm", { id: req.id, yes }); };
  const paint = () => {
    const ring = `<svg viewBox="0 0 38 38"><circle cx="19" cy="19" r="16" fill="none" stroke="rgb(255 255 255 / .14)" stroke-width="3.5"/><circle cx="19" cy="19" r="16" fill="none" stroke="rgb(255 176 32)" stroke-width="3.5" stroke-dasharray="${c}" stroke-dashoffset="${c * (1 - left / req.timeout_s)}" transform="rotate(-90 19 19)" stroke-linecap="round"/><text x="19" y="23.5" text-anchor="middle" fill="currentColor" font-size="12" font-weight="600">${left}</text></svg>`;
    draw("ask", ring, req.line, `${t("confirm_q")} ${loc(req.reason)}`,
      `<button class="btn btn-ghost btn-sm" id="no">${t("cancel")}</button><button class="btn btn-primary btn-sm" id="yes">${icon("check")}${t("allow")}</button>`);
    document.getElementById("no").onclick = () => answer(false);
    document.getElementById("yes").onclick = () => answer(true);
  };
  clearInterval(clock);
  paint();
  clock = setInterval(() => { left -= 1; if (left <= 0) clearInterval(clock); else paint(); }, 1000);
}

function hear() {
  clearInterval(clock);
  draw("", `<div class="bars">${"<i></i>".repeat(5)}</div>`, t("listening"), t("release"));
}

async function main() {
  const lang = async () => { const s = await invoke("get_state"); setLang(s.config.lang || s.lang); };
  await lang();
  await listen("listening", async (e) => { if (e.payload) { await lang(); hear(); } else busy(t("understanding"), ""); });
  await listen("mic-level", (e) => {
    const shape = [0.55, 0.85, 1, 0.8, 0.5];
    el.querySelectorAll(".bars i").forEach((b, i) => { b.style.transform = `scaleY(${Math.min(1, 0.12 + Math.sqrt(e.payload) * 1.3 * shape[i])})`; });
  });
  await listen("brain", async ({ payload: ev }) => {
    switch (ev.type) {
      case "started": await lang(); task = ev.text; busy(task, t("working")); break;
      case "thinking": busy(task, `${t("thinking")} ${ev.step}`); break;
      case "line": busy(task, ev.raw); break;
      case "say": busy(ev.text, task); break;
      case "ask_confirm": ask(ev.request); break;
      case "error": task = loc(ev.message); break;
      case "finished": {
        clearInterval(clock);
        const good = ["done", "planned"].includes(ev.outcome);
        draw(good ? "done" : "bad", MARK, ev.summary || (ev.outcome === "failed" ? task : t("o_" + ev.outcome)), ev.summary ? t("o_" + ev.outcome) : "", openBtn());
        bind();
      }
    }
  });
}
main();
