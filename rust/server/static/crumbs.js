// The breadcrumbs bar, down the left side of the page.
//
// The server draws the bar from two cookies: the pages visited, newest first,
// and the width of the bar and whether it is folded. This script changes
// them when the user does something here.
//
// A crumb clicked, released before the mouse moves 5 pixels, opens its page.
// Moved further, it is dragged: dropped in the outline of a project, on the
// organize or add/remove view, the requirement is added there, or moved
// there with its branch if the project has it already (project.js does
// that). Any boxed r or p link of the page, crumbs included, dragged onto
// the bar, or onto the folded strip, goes on top of it.
//
// The arrow at the top folds the bar to a thin strip, and unfolds it. The
// right edge is dragged to change the width; double-clicking it sets the
// starting width again.
//
// The projects, at most ten, are shown above the requirements; the stack
// keeps every page in its order, for where to go after a delete.
//
// `window.littlerCrumbs.forget(entry)` takes a page off the stack, and gives
// the address of the page then on top, for after a requirement is deleted.
"use strict";

(() => {
  const STACK_COOKIE = "littler_crumbs";
  const LOOK_COOKIE = "littler_bar";
  const MOST = 250;
  const SHOWN_PROJECTS = 10;
  const DRAG_PX = 5;
  const COOKIE_END = "; path=/; max-age=31536000; samesite=strict";

  function readCookie(name) {
    for (const pair of document.cookie.split(";")) {
      const [key, ...value] = pair.trim().split("=");
      if (key === name) return value.join("=");
    }
    return "";
  }

  function stack() {
    return readCookie(STACK_COOKIE).split(".").filter(Boolean);
  }

  function saveStack(entries) {
    document.cookie = `${STACK_COOKIE}=${entries.slice(0, MOST).join(".")}${COOKIE_END}`;
  }

  // The address of a page kept on the stack.
  function addressOf(entry) {
    if (entry === "requirements") return "/requirements";
    if (entry === "projects") return "/projects";
    if (entry === "config") return "/config";
    if (entry === "new") return "/requirement/new";
    if (/^r\d{8}$/.test(entry)) return `/requirement/${entry}`;
    if (/^p\d{6}$/.test(entry)) return `/project/${entry}`;
    return null;
  }

  // The requirement or project a boxed link leads to, if it is one.
  function entryOf(link) {
    const href = link.getAttribute("href") ?? "";
    const found = href.match(/^\/requirement\/(r\d{8})(\/p\d{6})?$/) ?? href.match(/^\/project\/(p\d{6})(\/|$)/);
    return found ? found[1] : null;
  }

  window.littlerCrumbs = {
    forget(entry) {
      const entries = stack().filter((kept) => kept !== entry);
      saveStack(entries);
      for (const kept of entries) {
        const address = addressOf(kept);
        if (address) return address;
      }
      return "/requirements";
    },
  };

  const bar = document.getElementById("crumbs");
  if (!bar) return;
  const projects = document.getElementById("crumb-projects");
  const requirements = document.getElementById("crumb-requirements");
  const fold = document.getElementById("crumbs-fold");
  const edge = document.getElementById("crumbs-resize");

  // --- Look ---

  function saveLook() {
    const parts = [];
    const width = bar.style.getPropertyValue("--crumbs-width");
    if (width) parts.push(`w${Math.round(parseFloat(width))}`);
    if (bar.classList.contains("folded")) parts.push("f");
    document.cookie = `${LOOK_COOKIE}=${parts.join(".")}${COOKIE_END}`;
  }

  fold.addEventListener("click", () => {
    const folded = bar.classList.toggle("folded");
    fold.innerHTML = folded ? "&rsaquo;" : "&lsaquo;";
    fold.title = folded ? "Unfold the breadcrumbs" : "Fold the breadcrumbs";
    fold.setAttribute("aria-expanded", String(!folded));
    saveLook();
  });

  edge.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    edge.setPointerCapture(event.pointerId);
    edge.classList.add("dragging");
    const left = bar.getBoundingClientRect().left;
    const move = (moved) => {
      const width = Math.min(Math.max(moved.clientX - left, 48), window.innerWidth / 2);
      bar.style.setProperty("--crumbs-width", `${Math.round(width)}px`);
    };
    const stop = () => {
      edge.classList.remove("dragging");
      edge.removeEventListener("pointermove", move);
      edge.removeEventListener("pointerup", stop);
      edge.removeEventListener("pointercancel", stop);
      saveLook();
    };
    edge.addEventListener("pointermove", move);
    edge.addEventListener("pointerup", stop);
    edge.addEventListener("pointercancel", stop);
  });

  edge.addEventListener("dblclick", () => {
    bar.style.removeProperty("--crumbs-width");
    saveLook();
  });

  // --- Putting a link on top ---

  function putOnTop(entry) {
    saveStack([entry, ...stack().filter((kept) => kept !== entry)]);
    const project = entry.startsWith("p");
    const group = project ? projects : requirements;
    const list = group.querySelector(".crumb-list");
    for (const item of list.querySelectorAll(".crumb-item")) {
      if (entryOf(item.firstElementChild) === entry) item.remove();
    }
    const item = document.createElement("div");
    item.className = "crumb-item";
    const link = document.createElement("a");
    link.href = addressOf(entry);
    link.className = `badge index-badge${project ? " p-index-badge" : ""} crumb`;
    link.draggable = false;
    link.textContent = entry;
    item.append(link);
    list.prepend(item);
    group.hidden = false;
    // The projects beyond the tenth stay on the stack, out of the bar.
    if (project) [...list.children].slice(SHOWN_PROJECTS).forEach((extra) => extra.remove());
    bar.classList.remove("flash");
    void bar.offsetWidth; // starts the flash again if it is still running
    bar.classList.add("flash");
  }

  // --- Dragging ---

  // A press on a boxed link: { link, entry, x, y, pointer }, and once the
  // mouse has moved far enough, `ghost`, the copy that follows it.
  let press = null;
  // After a drag, the click that ends it does not open the link.
  let swallowClick = false;

  function overBar(event) {
    const box = bar.getBoundingClientRect();
    return (
      event.clientX >= box.left &&
      event.clientX <= box.right &&
      event.clientY >= box.top &&
      event.clientY <= box.bottom
    );
  }

  // Crumbs can be dropped in a project's outline, which project.js handles.
  function outlineDrop() {
    return press.link.classList.contains("crumb") ? window.littlerCrumbDrop : undefined;
  }

  document.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || press) return;
    const link = event.target.closest?.("a.index-badge[href]");
    if (!link || link.closest(".crumb-ghost")) return;
    const entry = entryOf(link);
    if (!entry) return;
    press = { link, entry, x: event.clientX, y: event.clientY, pointer: event.pointerId, ghost: null };
  });

  // Links are dragged here, not by the browser.
  document.addEventListener("dragstart", (event) => {
    if (event.target.closest?.("a.index-badge[href]")) event.preventDefault();
  });

  document.addEventListener("pointermove", (event) => {
    if (!press || event.pointerId !== press.pointer) return;
    if (!press.ghost) {
      if (Math.hypot(event.clientX - press.x, event.clientY - press.y) < DRAG_PX) return;
      press.ghost = press.link.cloneNode(true);
      press.ghost.classList.add("crumb-ghost");
      press.ghost.removeAttribute("id");
      document.body.append(press.ghost);
      document.body.classList.add("crumb-dragging");
      window.getSelection()?.removeAllRanges();
    }
    press.ghost.style.left = `${event.clientX + 8}px`;
    press.ghost.style.top = `${event.clientY + 8}px`;
    const onBar = overBar(event);
    bar.classList.toggle("drop-here", onBar);
    outlineDrop()?.move(onBar ? null : event, press.entry);
  });

  function endPress(event, dropped) {
    const { ghost, entry } = press;
    const drop = outlineDrop();
    press = null;
    if (!ghost) return;
    ghost.remove();
    document.body.classList.remove("crumb-dragging");
    bar.classList.remove("drop-here");
    swallowClick = true;
    setTimeout(() => (swallowClick = false), 0);
    if (!dropped) {
      drop?.cancel();
    } else if (overBar(event)) {
      drop?.cancel();
      putOnTop(entry);
    } else {
      drop?.drop(event, entry);
    }
  }

  document.addEventListener("pointerup", (event) => {
    if (press && event.pointerId === press.pointer) endPress(event, true);
  });

  document.addEventListener("pointercancel", (event) => {
    if (press && event.pointerId === press.pointer) endPress(event, false);
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && press?.ghost) endPress(event, false);
  });

  document.addEventListener(
    "click",
    (event) => {
      if (!swallowClick) return;
      swallowClick = false;
      event.preventDefault();
      event.stopPropagation();
    },
    true,
  );
})();
