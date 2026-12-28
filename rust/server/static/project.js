// Sends the changes made on the project page in the background, without
// reloading the page.
//
// Config view: a box for each of the project's fields. The first change
// starts a one-second timer. When it runs out, or when the cursor leaves the
// box, each field that changed is sent on its own, so each is a change that
// can be undone on its own. If the server refuses one, a message explains
// why, and the field is sent again with the next change.
//
// Add/remove view: the minus of a requirement in the project takes it out,
// and those below it take its place; the plus of a requirement not in the
// project adds it at the end of the outline. The answer replaces both lists.
// The filter bar between them (filter.js) filters the requirements not in the
// project. The line above the filter bar is dragged to share the room between
// the two lists, and the share is kept in this browser. Scrolling either list
// sideways scrolls the other list and the filter bar with it, so that the
// columns stay lined up.
//
// Organize and add/remove views: the handle of a row of the outline drags
// it, with everything below it. A line shows where it will go, and a
// highlighted row means it will go last below that row. In the add/remove
// view, the handle of a requirement not in the project drags it into the
// outline, which adds it there, and a requirement of the outline dropped on
// the list of requirements not in the project is removed, as its minus does.
// Dropped anywhere else, nothing happens.
//
// Organize and add/remove views: a requirement's crumb from the breadcrumbs
// bar (crumbs.js), dropped in the outline, is added there, or moved there
// with its branch if the project has it already. The same line and
// highlight show where it will go. A project's crumb is refused.
//
// Organize and add/remove views: the chevron collapses a row; which rows are
// collapsed is kept in this browser, for each project, and shared by both
// views.
//
// Columns: dragging the right edge of a column header changes the width of
// that column in every list of the page, and double-clicking it sets the
// starting width again. The widths are kept in this browser.
//
// Ctrl+Z (Cmd+Z on a Mac) undoes the latest change made on this project's
// views, and Ctrl+Shift+Z (Cmd+Shift+Z) redoes it, everywhere on the page.
"use strict";

const EDIT_HEADER = { "x-littler-edit": "1" };
const DELAY_MS = 1000;
const NOTE_MS = 3000;

const project = document.getElementById("project");
const shownName = document.getElementById("project-name");
const outline = document.getElementById("outline");
const available = document.getElementById("available"); // add/remove view only
const configForm = document.querySelector('form[data-part="config"]'); // config view only
const problem = document.getElementById("problem");
const problemText = document.getElementById("problem-text");

let noteTimer = null;

function showProblem(message) {
  clearTimeout(noteTimer);
  problemText.textContent = message;
  problem.classList.replace("alert-secondary", "alert-danger");
  problem.classList.remove("d-none");
}

function hideProblem() {
  problem.classList.add("d-none");
}

// A short note in the same box, which goes away by itself.
function showNote(message) {
  clearTimeout(noteTimer);
  problemText.textContent = message;
  problem.classList.replace("alert-danger", "alert-secondary");
  problem.classList.remove("d-none");
  noteTimer = setTimeout(hideProblem, NOTE_MS);
}

document.getElementById("problem-close").addEventListener("click", hideProblem);

// Sends a form body. Returns the answer's text, or null if it was refused,
// in which case the problem is shown.
// Requests sent and not yet answered.
let unanswered = 0;

async function send(url, body, keepalive) {
  unanswered++;
  try {
    const response = await fetch(url, {
      method: "POST",
      headers: EDIT_HEADER,
      body,
      keepalive,
    });
    const text = await response.text();
    if (response.ok) return text;
    showProblem(text);
  } catch (error) {
    showProblem("The server cannot be reached. Is it still running?");
  } finally {
    unanswered--;
  }
  return null;
}

// One request at a time, so that changes arrive in the order they were made.
let sending = Promise.resolve();

function inTurn(task) {
  sending = sending.then(task);
}

// Show the outline and the list of requirements not in the project as the
// server has them now.
function showParts(parts) {
  outline.innerHTML = parts.outline;
  if (available) available.innerHTML = parts.available;
  applyCollapsed();
  if (filterBar) filterBar.apply();
}

// --- Config view: the fields ---

const changed = new Set(); // fields changed since the last send
const refused = new Set(); // fields the server refused, sent again next time
let fieldTimer = null;

function sendFields(leaving) {
  clearTimeout(fieldTimer);
  fieldTimer = null;
  if (!configForm || changed.size === 0) return;
  const names = new Set([...changed, ...refused]);
  changed.clear();
  for (const name of names) {
    const box = configForm.elements[name];
    // Short indexes are written in full before the field is sent.
    window.littlerExpandNow?.(box);
    const body = new URLSearchParams({ [name]: box.value });
    const task = async () => {
      const answer = await send(configForm.action, body, leaving);
      if (answer === null) {
        refused.add(name);
        return;
      }
      refused.delete(name);
      shownName.innerHTML = JSON.parse(answer).html;
      hideProblem();
    };
    // The page is going away, so the request cannot wait for others.
    if (leaving) task();
    else inTurn(task);
  }
}

// Puts the values of the project's fields in their boxes.
function showValues(values) {
  if (!configForm) return;
  for (const [name, value] of values) {
    const box = configForm.elements[name];
    if (box) box.value = value;
  }
}

if (configForm) {
  configForm.addEventListener("input", (event) => {
    if (!event.target.name) return;
    changed.add(event.target.name);
    if (fieldTimer === null) fieldTimer = setTimeout(sendFields, DELAY_MS, false);
  });
  // A choice is sent at once.
  configForm.addEventListener("change", (event) => {
    if (event.target.tagName === "SELECT") sendFields(false);
  });
  // The cursor left a box: send now rather than wait.
  configForm.addEventListener("focusout", () => sendFields(false));
  // The fields are only sent by the timer and when leaving a box, so
  // pressing Enter does nothing.
  configForm.addEventListener("submit", (event) => event.preventDefault());
  // Leaving the page: send the fields, and tell the next page if changes
  // are still on their way.
  window.addEventListener("pagehide", () => {
    sendFields(true);
    if (unanswered > 0) window.littlerLeftWithChanges?.();
  });
}

// The Exit button sends the fields not sent yet before the server stops.
window.littlerFlush = () => {
  sendFields(false);
  return sending;
};

// --- Add/remove view ---

// The filter of the requirements not in the project, kept for each project.
const filterBar = available
  ? setupFilterBar({
      key: `littler:filter:project:${outline.dataset.project}`,
      getRows: () => [...available.querySelectorAll(".available-row")],
    })
  : null;

// The minus of each requirement in the project.
outline.addEventListener("click", (event) => {
  const button = event.target.closest(".outline-remove");
  if (!button || !outline.classList.contains("removing")) return;
  button.disabled = true; // one click, one removal
  changeOutline(outline.dataset.remove, { r: button.closest(".outline-row").dataset.r });
});

// The plus of each requirement not in the project.
if (available) {
  // Listening on the list also covers the buttons of lists received later.
  available.addEventListener("click", (event) => {
    const button = event.target.closest("button[data-r]");
    if (!button) return;
    button.disabled = true; // one click, one add
    const body = new URLSearchParams({ r: button.dataset.r });
    inTurn(async () => {
      const answer = await send(available.dataset.add, body, false);
      if (answer === null) {
        button.disabled = false;
        return;
      }
      showParts(JSON.parse(answer));
      hideProblem();
    });
  });
}

// --- Undo and redo ---

document.addEventListener("keydown", (event) => {
  const command = event.ctrlKey || event.metaKey;
  if (!command || event.altKey || event.key.toLowerCase() !== "z") return;
  // Not the browser's own undo of the typing in a box.
  event.preventDefault();
  step(event.shiftKey ? project.dataset.redo : project.dataset.undo);
});

function step(url) {
  // Fields not sent yet are a change too: send them first, so they can be
  // undone.
  sendFields(false);
  inTurn(async () => {
    const answer = await send(url, null, false);
    if (answer === null) return;
    const { note, name, parts } = JSON.parse(answer);
    if (name !== null) {
      shownName.innerHTML = name.html;
      showValues(name.values);
      window.littlerShowLinks?.();
    }
    if (parts !== null) showParts(parts);
    showNote(note);
  });
}

// --- Organize view ---

const organizing = outline.classList.contains("organizing");
const removing = outline.classList.contains("removing");

function rows() {
  return [...outline.querySelectorAll(".outline-row")];
}

function depthOf(row) {
  return Number(row.dataset.depth);
}

// A row and the rows below it in the outline.
function branchOf(row) {
  const all = rows();
  const branch = [row];
  for (let i = all.indexOf(row) + 1; i < all.length && depthOf(all[i]) > depthOf(row); i++) {
    branch.push(all[i]);
  }
  return branch;
}

// Sends a change of the outline and shows the outline the server answers with.
function changeOutline(url, fields) {
  inTurn(async () => {
    const answer = await send(url, new URLSearchParams(fields), false);
    if (answer === null) return;
    showParts(JSON.parse(answer));
    hideProblem();
  });
}

// Collapsing: the r indexes of the collapsed rows, kept in this browser.
const collapsedKey = `littler:collapsed:${outline.dataset.project}`;
const collapsed = loadCollapsed();

function loadCollapsed() {
  try {
    return new Set(JSON.parse(localStorage.getItem(collapsedKey)) || []);
  } catch (error) {
    return new Set();
  }
}

function saveCollapsed() {
  try {
    localStorage.setItem(collapsedKey, JSON.stringify([...collapsed]));
  } catch (error) {
    // Storage may be turned off; collapsing then lasts until the page closes.
  }
}

// Hide the rows below collapsed rows, and point each chevron the right way:
// right when collapsed, down when open (the style turns it).
function applyCollapsed() {
  if (!organizing && !removing) return;
  let hideBelow = null; // the depth of the collapsed row being hidden under
  for (const row of rows()) {
    if (hideBelow !== null && depthOf(row) > hideBelow) {
      row.classList.add("d-none");
      continue;
    }
    hideBelow = null;
    row.classList.remove("d-none");
    const toggle = row.querySelector(".outline-toggle");
    const closed = !toggle.disabled && collapsed.has(row.dataset.r);
    row.classList.toggle("collapsed", closed);
    toggle.setAttribute("aria-expanded", String(!closed));
    if (closed) hideBelow = depthOf(row);
  }
}

if (organizing || removing) {
  applyCollapsed();

  // Listening on the outline also covers the rows it receives later.
  outline.addEventListener("click", (event) => {
    const row = event.target.closest(".outline-row");
    if (!row) return;
    if (event.target.closest(".outline-toggle")) {
      const r = row.dataset.r;
      if (!collapsed.delete(r)) collapsed.add(r);
      saveCollapsed();
      applyCollapsed();
    }
  });
}

if (organizing || removing) document.addEventListener("pointerdown", startDrag);

// Dragging: what is moved, and where it would go if dropped now.
let drag = null;
const dropLine = document.createElement("div");
dropLine.className = "drop-line";

function startDrag(event) {
  const handle = event.target.closest(".outline-handle");
  if (!handle || event.button !== 0) return;
  const row = handle.closest(".outline-row, .available-row");
  if (!row) return;
  event.preventDefault();
  // A requirement not in the project is added where it is dropped.
  const adding = row.classList.contains("available-row");
  const branch = adding ? [row] : branchOf(row);
  drag = { row, branch, adding, pointer: event.pointerId, target: null };
  for (const moving of branch) moving.classList.add("moving");
  document.body.classList.add("dragging");
  // The document hears the pointer wherever it goes on the page.
  document.addEventListener("pointermove", moveDrag);
  document.addEventListener("pointerup", endDrag);
  document.addEventListener("pointercancel", cancelDrag);
}

// Where a drop at the height `y` would put the dragged branch:
// { before: row }, { under: row }, or { end: true } for last at the top level.
function dropTarget(y) {
  const candidates = rows().filter(
    (row) => !row.classList.contains("d-none") && !drag.branch.includes(row),
  );
  for (let i = 0; i < candidates.length; i++) {
    const row = candidates[i];
    const box = row.getBoundingClientRect();
    if (y >= box.bottom) continue;
    const part = (y - box.top) / box.height;
    if (part < 0.25) return { before: row };
    if (part <= 0.75) return { under: row };
    const next = candidates[i + 1];
    return next ? { before: next } : { end: true };
  }
  return { end: true };
}

// Whether the pointer is over the outline's part of the page. On the organize
// view that is the whole page.
function overOutline(event) {
  if (!removing) return true;
  const box = document.getElementById("in-area").getBoundingClientRect();
  return event.clientY >= box.top && event.clientY <= box.bottom;
}

// Whether the pointer is over the list of requirements not in the project.
function overAvailable(event) {
  if (!removing) return false;
  const box = document.getElementById("out-area").getBoundingClientRect();
  return event.clientY >= box.top && event.clientY <= box.bottom;
}

function moveDrag(event) {
  if (event.pointerId !== drag.pointer) return;
  let target = null;
  if (overOutline(event)) target = dropTarget(event.clientY);
  else if (!drag.adding && overAvailable(event)) target = { remove: true };
  drag.target = target;
  showTarget(target);
}

function showTarget(target) {
  for (const row of outline.querySelectorAll(".drop-under")) row.classList.remove("drop-under");
  dropLine.remove();
  document.getElementById("out-area")?.classList.remove("drop-remove");
  if (!target) return;
  if (target.remove) {
    document.getElementById("out-area").classList.add("drop-remove");
    return;
  }
  if (target.under) {
    target.under.classList.add("drop-under");
    return;
  }
  // The line spans the whole row, as the highlight of a row does.
  let top;
  if (target.before) {
    top = target.before.offsetTop;
  } else {
    const shown = rows().filter((row) => !row.classList.contains("d-none"));
    const last = shown[shown.length - 1];
    top = last ? last.offsetTop + last.offsetHeight : 0;
  }
  dropLine.style.top = `${top}px`;
  dropLine.style.left = "0px";
  const width = outline.querySelector(".outline-row")?.offsetWidth ?? outline.offsetWidth;
  dropLine.style.width = `${width}px`;
  outline.append(dropLine);
}

function stopDrag() {
  const { branch } = drag;
  document.removeEventListener("pointermove", moveDrag);
  document.removeEventListener("pointerup", endDrag);
  document.removeEventListener("pointercancel", cancelDrag);
  for (const moving of branch) moving.classList.remove("moving");
  for (const row of outline.querySelectorAll(".drop-under")) row.classList.remove("drop-under");
  dropLine.remove();
  document.getElementById("out-area")?.classList.remove("drop-remove");
  document.body.classList.remove("dragging");
  const target = drag.target;
  drag = null;
  return target;
}

function endDrag(event) {
  if (event.pointerId !== drag.pointer) return;
  const r = drag.row.dataset.r;
  const adding = drag.adding;
  const target = stopDrag();
  if (!target) return; // not moved at all, or dropped where nothing happens
  if (target.remove) {
    changeOutline(outline.dataset.remove, { r });
    return;
  }
  const fields = { r };
  if (target.before) fields.before = target.before.dataset.r;
  if (target.under) fields.under = target.under.dataset.r;
  changeOutline(adding ? available.dataset.add : outline.dataset.move, fields);
}

function cancelDrag() {
  if (drag) stopDrag();
}

// A crumb of the breadcrumbs bar dragged over the page: crumbs.js says where
// the pointer is (null when it is over the bar), and drops or cancels it.
if (organizing || removing) {
  window.littlerCrumbDrop = {
    move(event, entry) {
      if (!entry.startsWith("r")) return;
      if (!drag) {
        const row = outline.querySelector(`.outline-row[data-r="${entry}"]`);
        const branch = row ? branchOf(row) : [];
        drag = { row, r: entry, branch, adding: !row, crumb: true, target: null };
        for (const moving of branch) moving.classList.add("moving");
      }
      drag.target = event && overOutline(event) ? dropTarget(event.clientY) : null;
      showTarget(drag.target);
    },
    drop(event, entry) {
      if (!entry.startsWith("r")) {
        if (overOutline(event)) {
          showProblem(`${entry} was not added: a project cannot be part of a project.`);
        }
        return;
      }
      if (!drag?.crumb) return;
      const adding = drag.adding;
      const target = stopDrag();
      if (!target) return;
      const fields = { r: entry };
      if (target.before) fields.before = target.before.dataset.r;
      if (target.under) fields.under = target.under.dataset.r;
      changeOutline(adding ? outline.dataset.add : outline.dataset.move, fields);
    },
    cancel() {
      if (drag?.crumb) stopDrag();
    },
  };
}

// Escape drops nothing.
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && drag) cancelDrag();
});

// --- Columns ---

const WIDTHS_KEY = "littler:widths:project";
const MIN_WIDTH = 24; // px
const root = document.documentElement;

function loadWidths() {
  let saved = {};
  try {
    saved = JSON.parse(localStorage.getItem(WIDTHS_KEY)) ?? {};
  } catch {
    // Keep the starting widths.
  }
  for (const [column, width] of Object.entries(saved)) {
    if (Number(width) > 0) root.style.setProperty(`--c-${column}`, `${Number(width)}px`);
  }
}

function saveWidths() {
  const widths = {};
  for (const handle of document.querySelectorAll(".pheader .resize")) {
    const column = handle.dataset.column;
    const width = root.style.getPropertyValue(`--c-${column}`);
    if (width) widths[column] = parseFloat(width);
  }
  localStorage.setItem(WIDTHS_KEY, JSON.stringify(widths));
}

document.addEventListener("pointerdown", (event) => {
  const handle = event.target.closest(".pheader .resize");
  if (!handle || event.button !== 0) return;
  event.preventDefault();
  const column = handle.dataset.column;
  const start = handle.parentElement.getBoundingClientRect().width;
  const startX = event.clientX;
  handle.classList.add("dragging");
  handle.setPointerCapture(event.pointerId);
  const move = (e) => {
    const width = Math.max(MIN_WIDTH, Math.round(start + e.clientX - startX));
    root.style.setProperty(`--c-${column}`, `${width}px`);
  };
  const end = () => {
    handle.classList.remove("dragging");
    handle.removeEventListener("pointermove", move);
    handle.removeEventListener("pointerup", end);
    handle.removeEventListener("pointercancel", end);
    saveWidths();
  };
  handle.addEventListener("pointermove", move);
  handle.addEventListener("pointerup", end);
  handle.addEventListener("pointercancel", end);
});

document.addEventListener("dblclick", (event) => {
  const handle = event.target.closest(".pheader .resize");
  if (!handle) return;
  root.style.removeProperty(`--c-${handle.dataset.column}`);
  saveWidths();
});

loadWidths();

// --- Add/remove view: the room of each list ---

const SPLIT_KEY = "littler:split:project";
const splitter = document.getElementById("splitter");

// The share of the room given to the list of requirements in the project.
function setSplit(share) {
  const top = Math.min(0.9, Math.max(0.1, share));
  document.getElementById("in-area").style.flexGrow = String(top);
  document.getElementById("out-area").style.flexGrow = String(1 - top);
  return top;
}

if (splitter) {
  const saved = Number(localStorage.getItem(SPLIT_KEY));
  setSplit(saved > 0 ? saved : 0.5);
  splitter.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const inArea = document.getElementById("in-area");
    const outArea = document.getElementById("out-area");
    const startY = event.clientY;
    const inStart = inArea.getBoundingClientRect().height;
    const room = inStart + outArea.getBoundingClientRect().height;
    let share = inStart / room;
    splitter.classList.add("dragging");
    splitter.setPointerCapture(event.pointerId);
    const move = (e) => {
      share = setSplit((inStart + e.clientY - startY) / room);
    };
    const end = () => {
      splitter.classList.remove("dragging");
      splitter.removeEventListener("pointermove", move);
      splitter.removeEventListener("pointerup", end);
      splitter.removeEventListener("pointercancel", end);
      localStorage.setItem(SPLIT_KEY, String(share));
    };
    splitter.addEventListener("pointermove", move);
    splitter.addEventListener("pointerup", end);
    splitter.addEventListener("pointercancel", end);
  });
}

// Add/remove view: the two lists and the filter bar share one sideways
// position. The filter bar has no scroll bar of its own; it follows the lists.
if (removing) {
  const linked = ["in-area", "filter-bar", "out-area"].map((id) => document.getElementById(id));
  for (const area of linked) {
    area.addEventListener("scroll", () => {
      for (const other of linked) {
        // Only a change is set, so the scroll events this sets end here.
        if (other !== area && other.scrollLeft !== area.scrollLeft) other.scrollLeft = area.scrollLeft;
      }
    });
  }
}
