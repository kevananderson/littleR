// The pop-up over a requirement's title or r index: resting the mouse on one
// for half a second shows the requirement's type, title and requirement near
// the mouse. It goes away when the mouse leaves, when the page scrolls, on a
// click or key, and while a requirement is dragged.
//
// The parts that show it are of two kinds:
// - a part with the class `has-pop`, inside a row whose data gives the
//   title, as HTML with its r indexes boxed, and the requirement
//   (`data-title`, `data-requirement`), and which shows the type in a
//   `.type-badge`;
// - any other boxed link to a requirement or a project (`a.index-badge`),
//   whose pop-up the server gives at its address followed by `/summary`. A
//   project's pop-up shows its name and how many requirements it holds.
//
// It is on every page.
"use strict";

// Its own scope, as the page's other scripts share the global one.
(() => {
  const POPUP_DELAY_MS = 500;
  // The room left between the mouse and the pop-up, and around the window.
  const POPUP_GAP_PX = 12;

  const popup = document.createElement("div");
  popup.id = "popup";
  popup.className = "position-fixed bg-body border rounded shadow p-2 d-none";
  popup.setAttribute("role", "tooltip");
  Object.assign(popup.style, { maxWidth: "30rem", zIndex: "1080", pointerEvents: "none" });
  document.body.append(popup);

  let popupTimer = null;
  let popupTarget = null; // the part the mouse rests on
  let mouse = { x: 0, y: 0 };

  function hidePopup() {
    clearTimeout(popupTimer);
    popupTimer = null;
    popupTarget = null;
    popup.classList.add("d-none");
  }

  // What each summary address answered, kept for the life of the page.
  const summaries = new Map();

  // The address that answers what the pop-up shows of a boxed link, or null.
  function summaryAddress(target) {
    const href = target.getAttribute("href") ?? "";
    // A requirement shown as part of a project has the summary of the requirement.
    const found = href.match(/^\/(requirement\/r\d{8}|project\/p\d{6})(\/p\d{6})?$/);
    return found ? `/${found[1]}/summary` : null;
  }

  // Fill the pop-up with a requirement: its type box, its title (HTML made by
  // the server, with its r indexes boxed) and its requirement.
  function fillRequirement(badge, title, text) {
    popup.replaceChildren();
    if (badge) {
      badge.classList.add("mb-1");
      popup.append(badge);
    }
    const heading = document.createElement("div");
    heading.className = "fw-bold";
    if (title) heading.innerHTML = title;
    else heading.innerHTML = '<em class="fw-normal text-body-secondary">(no title)</em>';
    popup.append(heading);
    if (text) {
      const body = document.createElement("div");
      body.style.whiteSpace = "pre-wrap";
      body.textContent = text;
      popup.append(body);
    }
  }

  // Fill the pop-up from the row of `target`; false if there is nothing to show.
  function fillFromRow(target) {
    const row = target.closest("[data-r]");
    if (!row) return false;
    const badge = row.querySelector(".type-badge");
    const title = row.dataset.title ?? "";
    const text = row.dataset.requirement ?? "";
    if (!badge && !title && !text) return false;
    fillRequirement(badge?.cloneNode(true), title, text);
    return true;
  }

  // Fill the pop-up from what a summary address answered.
  function fillFromSummary(summary) {
    if ("count" in summary) {
      popup.replaceChildren();
      const heading = document.createElement("div");
      heading.className = "fw-bold";
      heading.innerHTML = summary.name;
      const count = document.createElement("div");
      count.textContent = `${summary.count} requirement${summary.count === 1 ? "" : "s"}`;
      popup.append(heading, count);
      return;
    }
    const badge = document.createElement("span");
    badge.className = "badge border text-body type-badge";
    badge.style.cssText = summary.style;
    badge.textContent = summary.type;
    fillRequirement(badge, summary.title, summary.requirement);
  }

  // The summary of a boxed link, asked of the server the first time.
  async function summaryOf(address) {
    if (!summaries.has(address)) {
      summaries.set(
        address,
        fetch(address)
          .then((response) => (response.ok ? response.json() : null))
          .catch(() => null),
      );
    }
    return summaries.get(address);
  }

  // Put the pop-up below and right of the mouse, inside the window.
  function placePopup() {
    popup.style.left = "0px";
    popup.style.top = "0px";
    const box = popup.getBoundingClientRect();
    let left = mouse.x + POPUP_GAP_PX;
    let top = mouse.y + POPUP_GAP_PX;
    if (left + box.width > innerWidth - POPUP_GAP_PX) left = innerWidth - POPUP_GAP_PX - box.width;
    if (top + box.height > innerHeight - POPUP_GAP_PX) top = mouse.y - POPUP_GAP_PX - box.height;
    popup.style.left = `${Math.max(POPUP_GAP_PX, left)}px`;
    popup.style.top = `${Math.max(POPUP_GAP_PX, top)}px`;
  }

  async function showPopup() {
    popupTimer = null;
    const target = popupTarget;
    if (!target || document.body.classList.contains("dragging")) return;
    if (target.classList.contains("has-pop")) {
      if (!fillFromRow(target)) return;
    } else {
      const summary = await summaryOf(summaryAddress(target));
      // The mouse may have left while the server answered.
      if (!summary || popupTarget !== target) return;
      fillFromSummary(summary);
    }
    popup.classList.remove("d-none");
    placePopup();
  }

  // The part the mouse is over that shows a pop-up: a part of a row, or a
  // boxed link to a requirement or a project.
  function popTarget(element) {
    const target = element.closest?.(".has-pop, a.index-badge");
    if (!target) return null;
    return target.classList.contains("has-pop") || summaryAddress(target) ? target : null;
  }

  document.addEventListener("mouseover", (event) => {
    const target = popTarget(event.target);
    if (target === popupTarget) return;
    hidePopup();
    if (!target) return;
    popupTarget = target;
    popupTimer = setTimeout(showPopup, POPUP_DELAY_MS);
  });

  document.addEventListener("mousemove", (event) => {
    mouse = { x: event.clientX, y: event.clientY };
  });

  document.addEventListener("mouseout", (event) => {
    if (!popupTarget) return;
    // Leaving for a part inside the same target is not leaving it.
    if (event.relatedTarget && popupTarget.contains(event.relatedTarget)) return;
    if (popTarget(event.target) === popupTarget) hidePopup();
  });

  document.addEventListener("pointerdown", hidePopup);
  document.addEventListener("keydown", hidePopup);
  document.addEventListener("scroll", hidePopup, true);
})();
