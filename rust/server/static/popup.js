// The pop-up over a requirement's title or r index: resting the mouse on one
// for half a second shows, near the mouse, the fields of the requirement the
// config's pop-up names, in its order. It goes away when the mouse leaves, when the page scrolls, on a
// click or key, and while a requirement is dragged.
//
// The parts that show it are of two kinds:
// - a part with the class `has-pop`, inside a row with the requirement's r
//   index (`data-r`);
// - any other boxed link to a requirement or a project (`a.index-badge`).
// The server gives what the pop-up shows at the requirement's or project's
// address followed by `/summary`, asked each time the pop-up is shown, so it
// is always current. A project's pop-up shows its name and how many
// requirements it holds.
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

  // The address that answers what the pop-up shows, or null.
  function summaryAddress(target) {
    if (target.classList.contains("has-pop")) {
      const r = target.closest("[data-r]")?.dataset.r;
      return r ? `/requirement/${r}/summary` : null;
    }
    const href = target.getAttribute("href") ?? "";
    // A requirement shown as part of a project has the summary of the requirement.
    const found = href.match(/^\/(requirement\/r\d{8}|project\/p\d{6})(\/p\d{6})?$/);
    return found ? `/${found[1]}/summary` : null;
  }

  // Fill the pop-up with a requirement's fields, each as the server made
  // its HTML: the type and select fields as boxes with no names, those next
  // to each other on one line, the title in bold, the requirement as it is,
  // the labels as theirs, and any other field after its name.
  function fillRequirement(summary) {
    popup.replaceChildren();
    let boxes = null; // the line the last boxes went on, while boxes follow each other
    for (const field of summary.fields) {
      if (field.kind === "type" || field.kind === "select") {
        if (!field.text) continue;
        if (!boxes) {
          boxes = document.createElement("div");
          boxes.className = "d-flex flex-wrap gap-1 mb-1";
          if (popup.childElementCount) boxes.classList.add("mt-1");
          popup.append(boxes);
        }
        const badge = document.createElement("span");
        if (field.kind === "type") {
          badge.className = "badge border text-body type-badge";
          badge.style.cssText = summary.style;
        } else {
          badge.className = "badge component-badge";
        }
        badge.innerHTML = field.html;
        boxes.append(badge);
        continue;
      }
      const part = document.createElement("div");
      if (field.kind === "title") {
        part.className = "fw-bold";
        part.innerHTML = field.html || '<em class="fw-normal text-body-secondary">(no title)</em>';
      } else if (field.kind === "labels") {
        part.innerHTML = field.html;
      } else {
        if (!field.html) continue;
        part.style.whiteSpace = "pre-wrap";
        if (field.kind !== "requirement") {
          // A small space sets a named field apart from the text above it.
          part.className = "mt-1";
          const name = document.createElement("span");
          name.className = "fw-bold fst-italic";
          name.textContent = `${field.label}: `;
          part.append(name);
        }
        part.insertAdjacentHTML("beforeend", field.html);
      }
      boxes = null;
      popup.append(part);
    }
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
    fillRequirement(summary);
  }

  // What the pop-up shows, asked of the server every time, never kept, so
  // that a change made anywhere shows at once. Null if it cannot be had.
  async function summaryOf(address) {
    try {
      const response = await fetch(address, { cache: "no-store" });
      return response.ok ? await response.json() : null;
    } catch (error) {
      return null;
    }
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
    const address = summaryAddress(target);
    if (!address) return;
    const summary = await summaryOf(address);
    // The mouse may have left while the server answered.
    if (!summary || popupTarget !== target) return;
    fillFromSummary(summary);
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
