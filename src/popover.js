const $ = (id) => document.getElementById(id);

async function render() {
  const [info, s] = await Promise.all([invoke("get_info"), invoke("get_settings")]);

  $("enabled").checked = !s.paused;
  document.body.classList.toggle("paused", s.paused);

  const status = $("status");
  status.className = "status";
  status.querySelector("button")?.remove();
  if (!info.configured) {
    status.classList.add("warn");
    $("status-text").textContent = "Set up an AI provider to start";
    const b = document.createElement("button");
    b.className = "link";
    b.textContent = "Set up";
    b.onclick = () => invoke("open_settings");
    status.appendChild(b);
  } else if (s.paused) {
    status.classList.add("off");
    $("status-text").textContent = "Paused · shortcuts are off";
  } else {
    $("status-text").textContent = `Ready · ${s.model}`;
  }

  $("list").innerHTML = s.modes
    .map(
      (m) => `<button class="row" data-id="${esc(m.id)}" title="Run on the selected text">
        ${iconHTML(m.icon)}<span class="name">${esc(m.name || "Untitled")}</span>${keysHTML(m.hotkey)}
      </button>`,
    )
    .join("");
  for (const row of document.querySelectorAll(".row")) {
    row.onclick = () => invoke("run_mode_now", { modeId: row.dataset.id });
  }
  await fitWindow(320);
  // Don't start with a focus ring on the switch when the panel opens.
  document.activeElement?.blur();
}

$("enabled").onchange = (e) => invoke("set_paused", { paused: !e.target.checked });
$("settings").onclick = () => invoke("open_settings");
$("quit").onclick = () => invoke("quit_app");
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") T.window.getCurrentWindow().hide();
});

initPlatform().then(render);
listen("settings-changed", render);
listen("popover-opened", render);
