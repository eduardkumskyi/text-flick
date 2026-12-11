// Shared helpers for all Text Flick windows.
const T = window.__TAURI__;
const invoke = T.core.invoke;
const listen = T.event.listen;
let OS = "macos";

const ICONS = {
  check: '<path d="M3 8.5l3 3 7-7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
  spark: '<path d="M8 1.5l1.6 4.4L14 7.5l-4.4 1.6L8 13.5 6.4 9.1 2 7.5l4.4-1.6z" fill="currentColor"/>',
  brief: '<rect x="2" y="5" width="12" height="8.5" rx="2" fill="currentColor"/><path d="M6 5V3.8C6 3.4 6.4 3 6.8 3h2.4c.4 0 .8.4.8.8V5" fill="none" stroke="currentColor" stroke-width="1.5"/>',
  globe: '<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M2 8h12M8 2c2 2 2 10 0 12M8 2c-2 2-2 10 0 12" fill="none" stroke="currentColor" stroke-width="1.3"/>',
  pen: '<path d="M3 13l1-3.5L10.5 3a1.4 1.4 0 012 0l.5.5a1.4 1.4 0 010 2L6.5 12z" fill="currentColor"/>',
  smile: '<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M5.5 9.5c1.3 1.5 3.7 1.5 5 0" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><circle cx="6" cy="6.5" r=".9" fill="currentColor"/><circle cx="10" cy="6.5" r=".9" fill="currentColor"/>',
  short: '<path d="M3 5h10M3 8h7M3 11h4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
};
const ICON_COLOR = { check: "blue", spark: "purple", brief: "gray", globe: "green", pen: "orange", smile: "pink", short: "teal" };
const ICON_NAMES = Object.keys(ICONS);

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
}

function iconHTML(name, cls = "") {
  const n = ICONS[name] ? name : "pen";
  return `<span class="ico i-${ICON_COLOR[n]} ${cls}"><svg viewBox="0 0 16 16">${ICONS[n]}</svg></span>`;
}

async function initPlatform() {
  const info = await invoke("get_info");
  OS = info.os;
  document.documentElement.classList.add(OS);
  return info;
}

// ---------- hotkeys ----------

function keyLabels(hk) {
  const mac = OS === "macos";
  const map = mac
    ? { Control: "⌃", Alt: "⌥", Shift: "⇧", Super: "⌘" }
    : { Control: "Ctrl", Alt: "Alt", Shift: "Shift", Super: "Win" };
  return hk.split("+").map((p) => map[p] ?? p.replace(/^(Key|Digit)/, ""));
}

function keysHTML(hk) {
  if (!hk) return '<span class="keys"><kbd class="empty">Set keys</kbd></span>';
  return `<span class="keys">${keyLabels(hk).map((k) => `<kbd>${esc(k)}</kbd>`).join("")}</span>`;
}

// ---------- word diff ----------

/** Word-level diff: returns [{type: "same"|"del"|"ins", text}]. */
function diffWords(a, b) {
  const A = a.split(/(\s+)/), B = b.split(/(\s+)/);
  const n = A.length, m = B.length;
  const L = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      L[i][j] = A[i] === B[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
  const out = [];
  const push = (type, text) => {
    const last = out[out.length - 1];
    if (last && last.type === type) last.text += text;
    else out.push({ type, text });
  };
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (A[i] === B[j]) { push("same", A[i]); i++; j++; }
    else if (L[i + 1][j] >= L[i][j + 1]) push("del", A[i++]);
    else push("ins", B[j++]);
  }
  while (i < n) push("del", A[i++]);
  while (j < m) push("ins", B[j++]);
  return out;
}

function diffHTML(a, b) {
  const parts = diffWords(a, b);
  let changes = 0;
  const html = parts
    .map((p) => {
      if (p.type === "same") return esc(p.text);
      if (!p.text.trim()) return p.type === "ins" ? esc(p.text) : "";
      if (p.type === "ins") changes++;
      return `<${p.type}>${esc(p.text.trim())}</${p.type}>${/\s$/.test(p.text) ? " " : ""}`;
    })
    .join("");
  return { html, changes };
}

/** Resize the current window to fit `.panel`. */
async function fitWindow(width) {
  const panel = document.querySelector(".panel");
  const h = Math.ceil(panel.getBoundingClientRect().height);
  await T.window.getCurrentWindow().setSize(new T.dpi.LogicalSize(width, h));
}
