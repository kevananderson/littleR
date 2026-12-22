// The Exit button of the menu: the page sends the changes it has not sent
// yet, the server writes every change to the files and stops, and the tab
// closes. A browser only lets a page close a tab that a script opened, so if
// the tab stays, the page says that littleR has stopped.
//
// A page with changes to send gives `window.littlerFlush`, which sends them
// and returns a promise kept once they are sent.
"use strict";

document.getElementById("exit")?.addEventListener("click", async (event) => {
  event.currentTarget.disabled = true;
  try {
    await window.littlerFlush?.();
  } catch (error) {
    // The server writes what it has; nothing more can be done here.
  }
  try {
    await fetch("/exit", { method: "POST", headers: { "x-littler-edit": "1" } });
  } catch (error) {
    // The server may stop before its answer arrives.
  }
  window.close();
  document.title = "littleR stopped";
  const main = document.createElement("main");
  main.className = "container-fluid mt-4";
  main.innerHTML = "<h1>littleR has stopped.</h1><p>You can close this tab.</p>";
  document.body.className = "";
  document.body.replaceChildren(main);
});
