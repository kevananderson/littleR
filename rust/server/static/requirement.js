// Sends the changes made on the requirement page in the background, without
// reloading the page.
//
// Text fields: the boxes are laid out in the order of the config, outside
// the text form but belonging to it (their `form` attribute), so the labels
// can come between them. The first change starts a one-second timer. When it runs out,
// or when the cursor leaves the field, each field that changed is sent on its
// own, so each is a change that can be undone on its own. If the server
// refuses one, the r index turns red, a message explains why, and the refused
// field is sent again with the next change.
//
// Labels: each form with `data-part` is sent when it is submitted, and the
// answer replaces the element named by its `data-replace`.
//
// Delete: after the browser asks to confirm, the requirement is deleted, and
// the page goes to the page on top of the breadcrumbs (crumbs.js), or to
// the Requirements page if there is none. It cannot be undone.
//
// Ctrl+Z (Cmd+Z on a Mac) undoes the latest change made on this page, and
// Ctrl+Shift+Z (Cmd+Shift+Z) redoes it, everywhere on the page, also inside
// a text box. While the note about it shows, what it added or changed is
// purple and what it removed is deep red; the removed parts then disappear.
"use strict";

const EDIT_HEADER = { "x-littler-edit": "1" };
const DELAY_MS = 1000;
const NOTE_MS = 3000;

const index = document.getElementById("index");
const problem = document.getElementById("problem");
const problemText = document.getElementById("problem-text");
const textForm = document.querySelector('form[data-part="text"]');
const labels = document.getElementById("labels");

let noteTimer = null;

function showProblem(message, invalid) {
  clearTimeout(noteTimer);
  problemText.textContent = message;
  problem.classList.replace("alert-secondary", "alert-danger");
  problem.classList.remove("d-none");
  if (invalid) index.classList.add("text-danger");
}

function clearProblem() {
  problem.classList.add("d-none");
  index.classList.remove("text-danger");
}

// A short note in the same box, which goes away by itself, together with
// the colors showing what an undo or redo changed.
function showNote(message) {
  clearTimeout(noteTimer);
  problemText.textContent = message;
  problem.classList.replace("alert-danger", "alert-secondary");
  problem.classList.remove("d-none");
  noteTimer = setTimeout(() => {
    problem.classList.add("d-none");
    clearHighlights();
  }, NOTE_MS);
}

document.getElementById("problem-close").addEventListener("click", () => {
  problem.classList.add("d-none");
  clearHighlights();
});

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
    // 422 means the change itself is not valid.
    showProblem(text, response.status === 422);
  } catch (error) {
    showProblem("The server cannot be reached. Is it still running?", false);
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

// --- Text fields ---

const changed = new Set(); // fields changed since the last send
const refused = new Set(); // fields the server refused
let timer = null;

document.addEventListener("input", (event) => {
  if (event.target.form !== textForm) return;
  changed.add(event.target.name);
  if (timer === null) timer = setTimeout(sendChanges, DELAY_MS);
});

// The cursor left a field: send now rather than wait.
document.addEventListener("focusout", (event) => {
  if (event.target.form === textForm) sendChanges(false);
});

// Leaving the page: send what is left, and tell the next page if changes are
// still on their way.
window.addEventListener("pagehide", () => {
  sendChanges(true);
  if (unanswered > 0) window.littlerLeftWithChanges?.();
});

// Text fields are only sent by the timer and when leaving a field, so pressing
// Enter in a one-line box does nothing.
textForm.addEventListener("submit", (event) => event.preventDefault());

function sendChanges(leaving) {
  clearTimeout(timer);
  timer = null;
  if (changed.size === 0) return;
  // A refused field is sent again, so the page and the server agree.
  const names = new Set([...changed, ...refused]);
  changed.clear();
  for (const name of names) {
    // Short indexes are written in full before the field is sent.
    window.littlerExpandNow?.(textForm.elements[name]);
    const body = new URLSearchParams({ [name]: textForm.elements[name].value });
    const task = async () => {
      const answer = await send(textForm.action, body, leaving);
      if (answer === null) {
        refused.add(name);
      } else {
        refused.delete(name);
        if (refused.size === 0) clearProblem();
      }
    };
    // The page is going away, so the requests cannot wait for each other.
    if (leaving) task();
    else inTurn(task);
  }
}

// The Exit button sends the fields not sent yet before the server stops.
window.littlerFlush = () => {
  sendChanges(false);
  return sending;
};

// --- Delete ---

const deleteButton = document.getElementById("delete");

deleteButton.addEventListener("click", () => {
  const title = textForm.elements.title?.value.trim() ?? "";
  const projects = deleteButton.dataset.projects;
  let message = `Delete ${index.textContent}${title ? ` "${title}"` : ""}?`;
  if (projects) message += `\n\nIt will also be removed from ${projects}.`;
  message += "\n\nThis cannot be undone.";
  if (!confirm(message)) return;
  // Changes not sent yet would only be refused once it is gone.
  clearTimeout(timer);
  timer = null;
  changed.clear();
  refused.clear();
  inTurn(async () => {
    if ((await send(deleteButton.dataset.delete, null, false)) !== null) {
      // The page then on top of the breadcrumbs, without this requirement.
      location.href = window.littlerCrumbs?.forget(index.textContent) ?? "/requirements";
    }
  });
});

// --- Labels ---

// Listening on the document also covers forms the page receives later, such
// as the buttons that remove labels.
document.addEventListener("submit", (event) => {
  const form = event.target.closest("form[data-replace]");
  if (!form) return;
  event.preventDefault();
  const body = new URLSearchParams(new FormData(form));
  inTurn(async () => {
    const answer = await send(form.action, body, false);
    if (answer === null) return;
    document.getElementById(form.dataset.replace).innerHTML = answer;
    if (form.dataset.part === "add-label") form.reset();
    problem.classList.add("d-none");
  });
});

// --- The type's color ---

// The box takes the color of the type chosen, as each choice in it has.
const typeSelect = textForm.elements.type;

function colorTypeSelect() {
  typeSelect.style.backgroundColor = typeSelect.selectedOptions[0]?.style.backgroundColor || "";
}

typeSelect.addEventListener("change", colorTypeSelect);

// --- Undo and redo ---

document.addEventListener("keydown", (event) => {
  const command = event.ctrlKey || event.metaKey;
  if (!command || event.altKey || event.key.toLowerCase() !== "z") return;
  // Not the browser's own undo of the typing in a box.
  event.preventDefault();
  step(event.shiftKey ? textForm.dataset.redo : textForm.dataset.undo);
});

function step(url) {
  // Typing not sent yet is a change too: send it first, so it can be undone.
  sendChanges(false);
  inTurn(async () => {
    const answer = await send(url, null, false);
    if (answer === null) return;
    const { note, fields, labels: labelsPart } = JSON.parse(answer);
    clearHighlights();
    if (fields) {
      for (const [name, value] of Object.entries(fields)) {
        const field = textForm.elements[name];
        // A field the page has no box for: the config has changed since.
        if (!field) continue;
        if (field.value !== value) highlightField(field, field.value, value);
        field.value = value;
      }
      colorTypeSelect();
      window.littlerShowLinks?.();
      // The fields now show what the server has.
      refused.clear();
      clearProblem();
    }
    if (labelsPart !== null) replaceLabels(labelsPart);
    showNote(note);
  });
}

// --- Showing what an undo or redo changed ---

// Typing or clicking ends the colors, so they never hide what is typed.
for (const type of ["keydown", "mousedown", "input"]) {
  document.addEventListener(type, clearHighlights);
}

function clearHighlights() {
  for (const cover of document.querySelectorAll(".undo-cover")) cover.remove();
  for (const gone of labels.querySelectorAll(".undo-removed")) gone.remove();
  for (const shown of document.querySelectorAll(".undo-added")) {
    shown.classList.remove("undo-added");
  }
}

function highlightField(field, before, after) {
  if (field.tagName === "SELECT") {
    field.classList.add("undo-added");
    return;
  }
  // A text box shows its text in one color, so a colored copy covers it.
  const cover = document.createElement("div");
  cover.className = field.className + " undo-cover";
  cover.setAttribute("aria-hidden", "true");
  for (const [kind, text] of diffWords(before, after)) {
    if (kind === "same") {
      cover.append(text);
    } else {
      const part = document.createElement("span");
      part.className = `undo-${kind}`;
      part.textContent = text;
      cover.append(part);
    }
  }
  const place = field.parentElement;
  place.style.position = "relative";
  Object.assign(cover.style, {
    left: `${field.offsetLeft}px`,
    top: `${field.offsetTop}px`,
    width: `${field.offsetWidth}px`,
    minHeight: `${field.offsetHeight}px`,
    whiteSpace: field.tagName === "TEXTAREA" ? "pre-wrap" : "pre",
  });
  place.append(cover);
}

// The words and spaces of two texts, each marked same, removed or added.
function diffWords(before, after) {
  const words = (text) => text.match(/\s+|\S+/g) || [];
  const a = words(before);
  const b = words(after);
  // Very long texts: show all of the old text removed and the new added.
  if (a.length * b.length > 1_000_000) {
    return [...a.map((w) => ["removed", w]), ...b.map((w) => ["added", w])];
  }
  // common[i][j]: how many words a[i..] and b[j..] have in common, in order.
  const common = Array.from({ length: a.length + 1 }, () => new Uint32Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      common[i][j] = a[i] === b[j]
        ? common[i + 1][j + 1] + 1
        : Math.max(common[i + 1][j], common[i][j + 1]);
    }
  }
  const parts = [];
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) {
      parts.push(["same", a[i]]);
      i++;
      j++;
    } else if (common[i + 1][j] >= common[i][j + 1]) {
      parts.push(["removed", a[i++]]);
    } else {
      parts.push(["added", b[j++]]);
    }
  }
  while (i < a.length) parts.push(["removed", a[i++]]);
  while (j < b.length) parts.push(["added", b[j++]]);
  return parts;
}

// Replace the labels, coloring the new ones and keeping the removed ones,
// in deep red, until the colors end.
function replaceLabels(part) {
  const labelsIn = (element) => new Map(
    [...element.querySelectorAll('form[data-part="remove-label"]')]
      .map((form) => [form.elements.label.value, form]),
  );
  const before = labelsIn(labels);
  labels.innerHTML = part;
  const after = labelsIn(labels);
  for (const [label, form] of after) {
    if (!before.has(label)) form.querySelector(".badge").classList.add("undo-added");
  }
  for (const [label, form] of before) {
    if (after.has(label)) continue;
    const badge = form.querySelector(".badge");
    badge.querySelector("button")?.remove();
    badge.classList.add("undo-removed");
    labels.append(badge);
  }
}
