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
