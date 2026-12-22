// The pop-up over a requirement's title or r index: resting the mouse on one
// for half a second shows the requirement's type, title and requirement near
// the mouse. It goes away when the mouse leaves, when the page scrolls, on a
// click or key, and while a requirement is dragged.
//
// The parts that show it have the class `has-pop`, inside a row whose data
// gives the title and requirement (`data-title`, `data-requirement`) and
// which shows the type in a `.type-badge`.
"use strict";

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

// Fill the pop-up from the row of `target`; false if there is nothing to show.
function fillPopup(target) {
  const row = target.closest("[data-r]");
  if (!row) return false;
  const badge = row.querySelector(".type-badge");
  const title = row.dataset.title ?? "";
  const text = row.dataset.requirement ?? "";
  if (!badge && !title && !text) return false;
  popup.replaceChildren();
  if (badge) {
    const kind = badge.cloneNode(true);
    kind.classList.add("mb-1");
    popup.append(kind);
  }
  const heading = document.createElement("div");
  heading.className = "fw-bold";
  if (title) heading.textContent = title;
  else heading.innerHTML = '<em class="fw-normal text-body-secondary">(no title)</em>';
  popup.append(heading);
  if (text) {
    const body = document.createElement("div");
    body.style.whiteSpace = "pre-wrap";
    body.textContent = text;
    popup.append(body);
  }
  return true;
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

function showPopup() {
  popupTimer = null;
  if (!popupTarget || document.body.classList.contains("dragging")) return;
  if (!fillPopup(popupTarget)) return;
  popup.classList.remove("d-none");
  placePopup();
}

document.addEventListener("mouseover", (event) => {
  const target = event.target.closest(".has-pop");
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
  if (event.target.closest(".has-pop") === popupTarget) hidePopup();
});

document.addEventListener("pointerdown", hidePopup);
document.addEventListener("keydown", hidePopup);
document.addEventListener("scroll", hidePopup, true);
