const $ = (id) => document.getElementById(id);
let state = null;

function render(p) {
  state = p;
  const panel = $("panel");
  panel.className = "panel" + (p.loading ? " loading" : p.error ? " error" : "");

  let meta;
  if (p.loading) {
    meta = '<span class="spinner"></span> Rewriting…';
    $("text").textContent = p.original;
  } else if (p.error) {
    meta = "Something went wrong";
    $("text").textContent = p.error;
  } else if (p.fixed === p.original) {
    meta = "Looks good — no changes";
    $("text").textContent = p.original;
  } else {
    const d = diffHTML(p.original, p.fixed);
    meta = d.changes === 1 ? "1 change" : `${d.changes} changes`;
    $("text").innerHTML = d.html;
  }
  $("head").innerHTML = `${iconHTML(p.icon, "sm")}<b>${esc(p.mode_name)}</b><span>· ${meta}</span>`;

  const ready = !p.loading && !p.error && p.fixed !== p.original;
  $("replace").hidden = !ready;
  $("retry").hidden = p.loading;
  fitWindow(400);
}

const decide = (action) => invoke("preview_decide", { action });
$("cancel").onclick = () => decide("cancel");
$("retry").onclick = () => decide("retry");
$("replace").onclick = () => decide("replace");

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") { e.preventDefault(); decide("cancel"); }
  else if (e.key === "Tab" && state && !state.loading) { e.preventDefault(); decide("retry"); }
  else if (e.key === "Enter" && !$("replace").hidden) { e.preventDefault(); decide("replace"); }
});

initPlatform();
listen("preview", (e) => render(e.payload));
