// Sends the changes made on the project page in the background, without
// reloading the page.
//
// Edit view: the first change to the name starts a one-second timer. When it
// runs out, or when the cursor leaves the box, the name is sent. If the server
// refuses it, a message explains why.
//
// Add view: the plus of a requirement adds it at the end of the outline. The
// answer replaces the outline and the list of requirements not in the project.
//
// Organize view: the handle of a row drags it, with everything below it. A
// line shows where it will go, and a highlighted row means it will go last
// below that row. The triangle collapses a row; which rows are collapsed is
// kept in this browser, for each project. The remove button takes a
// requirement out of the project, and those below it take its place.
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
const available = document.getElementById("available"); // add view only
const configForm = document.querySelector('form[data-part="config"]'); // edit view only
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
async function send(url, body, keepalive) {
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
}

// --- Edit view: the name ---

let nameChanged = false;
let nameTimer = null;

function sendName(leaving) {
  clearTimeout(nameTimer);
  nameTimer = null;
  if (!configForm || !nameChanged) return;
  nameChanged = false;
  const name = configForm.elements.name.value;
  const body = new URLSearchParams({ name });
  const task = async () => {
    if ((await send(configForm.action, body, leaving)) === null) return;
    shownName.textContent = name.trim();
    hideProblem();
  };
  // The page is going away, so the request cannot wait for others.
  if (leaving) task();
  else inTurn(task);
}

if (configForm) {
  configForm.addEventListener("input", () => {
    nameChanged = true;
    if (nameTimer === null) nameTimer = setTimeout(sendName, DELAY_MS, false);
  });
  // The cursor left the box: send now rather than wait.
  configForm.addEventListener("focusout", () => sendName(false));
  // The name is only sent by the timer and when leaving the box, so pressing
  // Enter does nothing.
  configForm.addEventListener("submit", (event) => event.preventDefault());
  window.addEventListener("pagehide", () => sendName(true));
}

// --- Add view: the plus of each requirement ---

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
  // A name not sent yet is a change too: send it first, so it can be undone.
  sendName(false);
  inTurn(async () => {
    const answer = await send(url, null, false);
    if (answer === null) return;
    const { note, name, parts } = JSON.parse(answer);
    if (name !== null) {
      shownName.textContent = name;
      if (configForm) configForm.elements.name.value = name;
    }
    if (parts !== null) showParts(parts);
    showNote(note);
  });
}

// --- Organize view ---

const organizing = outline.classList.contains("organizing");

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

// Hide the rows below collapsed rows, and point each triangle the right way.
function applyCollapsed() {
  if (!organizing) return;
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
    toggle.textContent = closed ? "\u25B8" : "\u25BE"; // right or down
    toggle.setAttribute("aria-expanded", String(!closed));
    if (closed) hideBelow = depthOf(row);
  }
}

if (organizing) {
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
    } else if (event.target.closest(".outline-remove")) {
      changeOutline(outline.dataset.remove, { r: row.dataset.r });
    }
  });

  outline.addEventListener("pointerdown", startDrag);
}

// Dragging: what is moved, and where it would go if dropped now.
let drag = null;
const dropLine = document.createElement("div");
dropLine.className = "drop-line";

function startDrag(event) {
  const handle = event.target.closest(".outline-handle");
  if (!handle || event.button !== 0) return;
  event.preventDefault();
  const row = handle.closest(".outline-row");
  const branch = branchOf(row);
  drag = { row, branch, pointer: event.pointerId, target: null };
  for (const moving of branch) moving.classList.add("moving");
  outline.classList.add("dragging");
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

function moveDrag(event) {
  if (event.pointerId !== drag.pointer) return;
  const target = dropTarget(event.clientY);
  drag.target = target;
  showTarget(target);
}

function showTarget(target) {
  for (const row of outline.querySelectorAll(".drop-under")) row.classList.remove("drop-under");
  dropLine.remove();
  if (target.under) {
    target.under.classList.add("drop-under");
    return;
  }
  let top;
  let left = 0;
  if (target.before) {
    top = target.before.offsetTop;
    left = parseFloat(target.before.style.paddingLeft) || 0;
    left = left * parseFloat(getComputedStyle(document.documentElement).fontSize);
  } else {
    const shown = rows().filter((row) => !row.classList.contains("d-none"));
    const last = shown[shown.length - 1];
    top = last.offsetTop + last.offsetHeight;
  }
  dropLine.style.top = `${top}px`;
  dropLine.style.left = `${left}px`;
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
  outline.classList.remove("dragging");
  const target = drag.target;
  drag = null;
  return target;
}

function endDrag(event) {
  if (event.pointerId !== drag.pointer) return;
  const r = drag.row.dataset.r;
  const target = stopDrag();
  if (!target) return; // not moved at all
  const fields = { r };
  if (target.before) fields.before = target.before.dataset.r;
  if (target.under) fields.under = target.under.dataset.r;
  changeOutline(outline.dataset.move, fields);
}

function cancelDrag() {
  if (drag) stopDrag();
}

// Escape drops nothing.
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && drag) cancelDrag();
});
