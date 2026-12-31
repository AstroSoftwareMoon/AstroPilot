// The companion: shows where AstroPilot is about to act, what it says, and
// what it draws in Guide mode. Click-through; never takes focus.
import { setLang, loc, esc } from "./i18n.js";

const T = window.__TAURI__;
const pilot = document.getElementById("pilot");
const bubble = document.getElementById("bubble");
const arrows = document.getElementById("arrows");
let last = null;
const inks = [];
// Where this window is and how many pointer units make one CSS pixel.
let place = { x: 0, y: 0, scale: window.devicePixelRatio || 1 };
const local = ([x, y]) => [(x - place.x) / place.scale, (y - place.y) / place.scale];
const quoted = (raw) => (raw.match(/"((?:[^"\\]|\\.)*)"/) || [])[1];

function moveTo(p) {
  const [x, y] = local(p);
  pilot.style.left = `${x}px`;
  pilot.style.top = `${y}px`;
  pilot.classList.add("on");
  last = [x, y];
  placeBubble();
}
function placeBubble() {
  if (!last || bubble.style.display === "none") return;
  const [x, y] = last;
  bubble.style.left = `${Math.min(x + 30, window.innerWidth - 380)}px`;
  bubble.style.top = `${Math.max(y - 8, 8)}px`;
}
function say(text, sub = "") {
  bubble.innerHTML = `${esc(text)}${sub ? `<small>${esc(sub)}</small>` : ""}`;
  bubble.style.display = "block";
  if (!last) last = [window.innerWidth / 2, window.innerHeight / 3];
  placeBubble();
}
function el(cls, css, html = "") {
  const d = document.createElement("div");
  d.className = cls;
  Object.assign(d.style, css);
  d.innerHTML = html;
  document.body.appendChild(d);
  inks.push(d);
  return d;
}
function clearInk() {
  inks.splice(0).forEach((d) => d.remove());
  arrows.querySelectorAll("line").forEach((l) => l.remove());
}
function ink(raw, p, k) {
  const verb = raw.split(/\s+/)[0];
  if (verb === "clear") return clearInk();
  if (!p) return;
  const [x, y] = local(p);
  if (verb === "point") {
    el("ink", { left: `${x - 16}px`, top: `${y - 16}px`, width: "26px", height: "26px" });
    const label = quoted(raw);
    if (label) el("ink-label", { left: `${x + 18}px`, top: `${y - 14}px` }, esc(label));
  } else if (verb === "circle") {
    const r = Math.max(18, (+raw.split(/\s+/)[3] || 30) * k);
    el("ink", { left: `${x - r}px`, top: `${y - r}px`, width: `${2 * r}px`, height: `${2 * r}px` });
  } else if (verb === "highlight") {
    const [, , , w, h] = raw.split(/\s+/).map((v) => Number(v) * k);
    el("ink box", { left: `${x - (w || 120) / 2}px`, top: `${y - (h || 40) / 2}px`, width: `${w || 120}px`, height: `${h || 40}px` });
  } else if (verb === "arrow") {
    const n = raw.split(/\s+/).map(Number);
    const dx = (n[3] - n[1]) * k, dy = (n[4] - n[2]) * k;
    const line = document.createElementNS("http://www.w3.org/2000/svg", "line");
    Object.entries({ x1: x - dx, y1: y - dy, x2: x, y2: y, stroke: "#b14dff", "stroke-width": 4, "stroke-linecap": "round", "marker-end": "url(#head)" }).forEach(([k, v]) => line.setAttribute(k, v));
    arrows.appendChild(line);
  }
  moveTo(p);
}

T.event.listen("overlay-place", ({ payload }) => { place = payload; });
T.event.listen("brain", ({ payload: ev }) => {
  switch (ev.type) {
    case "started": T.core.invoke("get_state").then((s) => setLang(s.config.lang || s.lang)); clearInk(); bubble.style.display = "none"; pilot.classList.add("on", "think"); pilot.classList.remove("paused"); break;
    case "thinking": pilot.classList.add("think"); break;
    case "line": pilot.classList.remove("think"); if (ev.screen) moveTo(ev.screen); if (ev.label) say(ev.label, ev.raw); break;
    case "ink": ink(ev.raw, ev.screen, (ev.unit || 1) / place.scale); break;
    case "say": say(ev.text); break;
    case "ask_confirm": pilot.classList.add("paused"); say(loc(ev.request.reason), ev.request.line); break;
    case "confirmed": pilot.classList.remove("paused"); break;
    case "finished": pilot.classList.remove("think", "paused"); if (ev.summary) say(ev.summary); setTimeout(() => pilot.classList.remove("on"), 1600); break;
  }
});
