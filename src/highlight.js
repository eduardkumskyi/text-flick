// Shimmer over the selection while working, then a result badge.
const $ = (id) => document.getElementById(id);

/** How many words were added/changed (for "Fixed N words"). */
function changedWords(original, fixed) {
  return diffWords(original, fixed)
    .filter((p) => p.type === "ins")
    .reduce((n, p) => n + p.text.trim().split(/\s+/).filter(Boolean).length, 0);
}

function render(p) {
  const stage = $("stage");
  const box = $("box");
  const badge = $("badge");

  if (p.state === "fade") {
    stage.classList.add("fade");
    return;
  }
  stage.classList.remove("fade");

  const onText = p.mode === "text";
  box.style.display = onText ? "block" : "none";
  box.style.width = `${p.w}px`;
  box.style.height = `${p.h}px`;
  box.className = p.state;

  // Badge goes to the right of the selection, vertically centred on it.
  badge.style.left = onText ? `${p.w + 8}px` : "0px";
  badge.style.top = onText ? `${Math.max(0, (p.h - 24) / 2)}px` : "0px";

  let html = "";
  if (p.state === "working") {
    html = onText ? "" : '<i class="spin"></i><span>Fixing…</span>';
  } else if (p.state === "fixed") {
    const n = changedWords(p.original, p.fixed);
    html = `✓ <span>${n > 0 ? `Fixed ${n} word${n === 1 ? "" : "s"}` : "Fixed"}</span>`;
  } else if (p.state === "same") {
    html = "✓ <span>Looks good</span>";
  } else if (p.state === "error") {
    html = `<span>${esc(p.message)}</span>`;
  }
  badge.className = p.state + (html ? " show" : "");
  badge.innerHTML = html;
}

initPlatform();
listen("highlight", (e) => render(e.payload));
