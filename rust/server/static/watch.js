// Tells the user when the configuration changed after the page was shown,
// as when it was changed on the Config page in another tab, and offers to
// load the page again.
//
// The breadcrumbs bar carries a mark of the config the page was drawn with.
// The page asks for the mark now when its tab is shown again, and every 30
// seconds while it is shown. A new mark is kept on the bar.
"use strict";

(() => {
  const CHECK_MS = 30000;
  const bar = document.getElementById("crumbs");
  if (!bar?.dataset.config) return;
  let note = null;

  function showNote() {
    if (note) return;
    note = document.createElement("div");
    note.className = "alert alert-warning shadow position-fixed bottom-0 end-0 m-3 d-flex align-items-center gap-3";
    note.style.zIndex = "1055";
    note.setAttribute("role", "status");
    note.id = "config-changed";
    const text = document.createElement("span");
    text.textContent = "The configuration was changed.";
    const reload = document.createElement("button");
    reload.type = "button";
    reload.className = "btn btn-sm btn-warning";
    reload.textContent = "Reload";
    reload.addEventListener("click", async () => {
      // Changes not sent yet are sent first.
      try {
        await window.littlerFlush?.();
      } catch (error) {
        // Reload anyway.
      }
      location.reload();
    });
    note.append(text, reload);
    document.body.append(note);
  }

  async function check() {
    if (document.visibilityState !== "visible") return;
    try {
      const response = await fetch("/config/stamp");
      if (!response.ok) return;
      const stamp = (await response.text()).trim();
      if (stamp && stamp !== bar.dataset.config) {
        bar.dataset.config = stamp;
        showNote();
      }
    } catch (error) {
      // The server may have stopped; nothing to tell about the config.
    }
  }

  document.addEventListener("visibilitychange", check);
  setInterval(check, CHECK_MS);
})();
