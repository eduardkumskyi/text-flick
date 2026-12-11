// Settings window.
const $ = (id) => document.getElementById(id);
let settings = null;

const PRESETS = [
  { id: "openai", name: "OpenAI", url: "https://api.openai.com/v1", models: [] },
  { id: "anthropic", name: "Anthropic (Claude)", url: "https://api.anthropic.com/v1", models: ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"] },
  { id: "openrouter", name: "OpenRouter", url: "https://openrouter.ai/api/v1", models: [] },
  { id: "groq", name: "Groq", url: "https://api.groq.com/openai/v1", models: [] },
  { id: "ollama", name: "Ollama (local)", url: "http://localhost:11434/v1", models: ["llama3.1", "qwen2.5", "gemma2"], local: true },
  { id: "lmstudio", name: "LM Studio (local)", url: "http://localhost:1234/v1", models: [], local: true },
  { id: "custom", name: "Custom", url: "", models: [] },
];

const presetFor = (url) =>
  PRESETS.find((p) => p.url && url.replace(/\/+$/, "") === p.url) ?? PRESETS.find((p) => p.id === "custom");

// ---------- AI provider ----------

function renderPresetUI() {
  const p = presetFor($("base-url").value.trim());
  $("preset").value = p.id;
  $("models").innerHTML = p.models.map((m) => `<option value="${esc(m)}"></option>`).join("");
  $("model").placeholder = p.models[0] ?? "Model name";
  // The key is never sent back to this window; we only know whether one is saved.
  $("api-key").placeholder = settings.has_api_key
    ? "Saved — paste a new key to replace"
    : p.local ? "Not needed for local models" : "Paste your API key";
  $("key-state").textContent = settings.has_api_key ? "Saved in the system keychain" : "";
  $("remove-key").hidden = !settings.has_api_key;
}

async function refreshKeyState() {
  const s = await invoke("get_settings");
  settings.has_api_key = s.has_api_key;
  $("api-key").value = "";
  renderPresetUI();
}

async function checkForUpdates() {
  const state = $("update-state");
  const btn = $("update-check");
  btn.disabled = true;
  state.className = "";
  state.textContent = "Checking…";
  $("update-download").hidden = true;
  try {
    const u = await invoke("check_update");
    if (u.available) {
      state.className = "new";
      state.textContent = `Version ${u.latest} is available.`;
      $("update-download").hidden = false;
    } else {
      state.className = "ok";
      state.textContent = "You're up to date.";
    }
  } catch (e) {
    state.className = "bad";
    state.textContent = String(e);
  } finally {
    btn.disabled = false;
  }
}

async function renderPermissions(info) {
  if (info.accessibility === null || info.accessibility === undefined) return; // not macOS
  $("permissions").hidden = false;
  const ok = info.accessibility;
  $("ax-state").textContent = ok ? "Granted" : "Not granted";
  $("ax-state").className = "badge " + (ok ? "ok" : "bad");
  $("ax-open").hidden = ok;
}

function choosePreset(id) {
  const p = PRESETS.find((x) => x.id === id);
  if (p.url) $("base-url").value = p.url;
  if (!p.models.includes($("model").value)) $("model").value = p.models[0] ?? "";
  renderPresetUI();
  save();
}

async function testAI() {
  const out = $("test-result");
  await save();
  out.className = "label hint";
  out.textContent = "Testing…";
  try {
    const r = await invoke("amend_text", { modeId: "fix", text: "i has went to the store yesterday" });
    out.className = "label hint ok";
    out.textContent = `✓ Works: “${r}”`;
  } catch (e) {
    out.className = "label hint bad";
    out.textContent = String(e);
  }
}

// ---------- shortcuts ----------

function hotkeyFromEvent(e) {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return null;
  const mods = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  return mods.length ? [...mods, e.code].join("+") : null;
}

function recordHotkey(btn, mode) {
  btn.classList.add("recording");
  btn.innerHTML = '<span class="keys"><kbd class="empty">Press keys…</kbd></span>';
  const onKey = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return done();
    const hk = hotkeyFromEvent(e);
    if (!hk) return;
    mode.hotkey = hk;
    done();
    save();
  };
  const done = () => {
    window.removeEventListener("keydown", onKey, true);
    btn.classList.remove("recording");
    btn.innerHTML = keysHTML(mode.hotkey);
  };
  window.addEventListener("keydown", onKey, true);
}

function renderModes(openId = null) {
  const list = $("modes");
  list.innerHTML = "";
  for (const mode of settings.modes) {
    const el = $("mode-tpl").content.firstElementChild.cloneNode(true);
    const q = (s) => el.querySelector(s);
    const edit = q(".mode-edit");

    const paintTitle = () => {
      q(".mode-title").textContent = mode.name || "Untitled";
      q(".mode-sub").textContent = mode.prompt;
    };
    paintTitle();
    q(".icon-btn").innerHTML = iconHTML(mode.icon);
    q(".keys-btn").innerHTML = keysHTML(mode.hotkey);
    q(".mode-name").value = mode.name;
    q(".mode-prompt").value = mode.prompt;

    const setOpen = (open) => { el.classList.toggle("open", open); edit.hidden = !open; };
    setOpen(mode.id === openId);
    q(".mode-open").onclick = () => setOpen(edit.hidden);
    q(".icon-btn").onclick = () => {
      mode.icon = ICON_NAMES[(ICON_NAMES.indexOf(mode.icon) + 1) % ICON_NAMES.length];
      q(".icon-btn").innerHTML = iconHTML(mode.icon);
      save();
    };
    q(".keys-btn").onclick = () => recordHotkey(q(".keys-btn"), mode);
    q(".mode-name").oninput = (e) => { mode.name = e.target.value; paintTitle(); saveSoon(); };
    q(".mode-prompt").oninput = (e) => { mode.prompt = e.target.value; paintTitle(); saveSoon(); };
    q(".remove").onclick = () => {
      settings.modes = settings.modes.filter((m) => m !== mode);
      renderModes();
      save();
    };
    list.appendChild(el);
  }
}

// ---------- load / save ----------

function fillForm() {
  $("preset").innerHTML = PRESETS.map((p) => `<option value="${p.id}">${esc(p.name)}</option>`).join("");
  $("base-url").value = settings.base_url;
  $("api-key").value = "";
  $("model").value = settings.model;
  $("preview").checked = settings.preview;
  $("extra").value = settings.extra_instructions;
  renderPresetUI();
  renderModes();
}

function readForm() {
  settings.base_url = $("base-url").value.trim();
  settings.api_key = $("api-key").value.trim();
  settings.model = $("model").value.trim();
  settings.preview = $("preview").checked;
  settings.extra_instructions = $("extra").value;
  return settings;
}

let statusTimer;
function setStatus(text, isError = false) {
  const s = $("status");
  s.textContent = text;
  s.classList.toggle("error", isError);
  clearTimeout(statusTimer);
  if (text && !isError) statusTimer = setTimeout(() => (s.textContent = ""), 1500);
}

async function save() {
  clearTimeout(saveTimer);
  const newKey = $("api-key").value.trim();
  try {
    await invoke("save_settings", { new: readForm() });
    setStatus("Saved");
    if (newKey) await refreshKeyState(); // moved to the keychain; clear the field
  } catch (e) {
    setStatus(String(e), true);
  }
}

let saveTimer;
function saveSoon() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(save, 500);
}

async function init() {
  const info = await initPlatform();
  settings = await invoke("get_settings");
  fillForm();
  $("version").textContent = info.version;
  $("update-check").onclick = checkForUpdates;
  $("update-download").onclick = () => invoke("open_page", { page: "releases" });
  for (const b of document.querySelectorAll("[data-page]")) {
    b.onclick = () => invoke("open_page", { page: b.dataset.page });
  }
  listen("check-update", checkForUpdates); // from the tray menu
  renderPermissions(info);
  $("autostart").checked = await invoke("get_autostart");

  $("autostart").onchange = async (e) => {
    try {
      await invoke("set_autostart", { enabled: e.target.checked });
      setStatus("Saved");
    } catch (err) {
      e.target.checked = !e.target.checked;
      setStatus(String(err), true);
    }
  };
  $("remove-key").onclick = async (e) => {
    e.preventDefault();
    if (!confirm("Remove the saved API key from this computer?")) return;
    await invoke("clear_api_key");
    await refreshKeyState();
    setStatus("API key removed");
  };
  $("ax-open").onclick = () => invoke("open_accessibility_settings");
  // Re-check the permission when the user comes back from System Settings.
  window.addEventListener("focus", async () => renderPermissions(await invoke("get_info")));

  $("preset").onchange = (e) => choosePreset(e.target.value);
  $("base-url").oninput = () => { renderPresetUI(); saveSoon(); };
  for (const id of ["api-key", "model", "extra"]) $(id).oninput = saveSoon;
  $("preview").onchange = save;
  $("test").onclick = testAI;
  $("add-mode").onclick = () => {
    const m = { id: "m" + Date.now(), name: "New shortcut", hotkey: "", prompt: "", icon: "pen" };
    settings.modes.push(m);
    renderModes(m.id);
    save();
  };
  $("reset-modes").onclick = async () => {
    if (!confirm("Replace your shortcuts with the defaults?")) return;
    settings.modes = await invoke("get_default_modes");
    renderModes();
    save();
  };
  // Keep "paused" in sync when it changes from the popover or tray.
  listen("settings-changed", async () => {
    settings.paused = (await invoke("get_settings")).paused;
  });
}

init();
