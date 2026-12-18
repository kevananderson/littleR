// Sends the changes made on the requirement page in the background, without
// reloading the page.
//
// Text fields: the first change starts a one-second timer. When it runs out,
// or when the cursor leaves the field, the fields that changed are sent. If
// the server refuses them, the r index turns red, a message explains why, and
// the refused fields are sent again with the next change.
//
// Labels: each form with `data-part` is sent when it is submitted, and the
// answer replaces the element named by its `data-replace`.
"use strict";

const EDIT_HEADER = { "x-littler-edit": "1" };
const DELAY_MS = 1000;

const index = document.getElementById("index");
const problem = document.getElementById("problem");
const problemText = document.getElementById("problem-text");
const textForm = document.querySelector('form[data-part="text"]');

function showProblem(message, invalid) {
  problemText.textContent = message;
  problem.classList.remove("d-none");
  if (invalid) index.classList.add("text-danger");
}

function clearProblem() {
  problem.classList.add("d-none");
  index.classList.remove("text-danger");
}

document.getElementById("problem-close").addEventListener("click", () => {
  problem.classList.add("d-none");
});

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
    // 422 means the change itself is not valid.
    showProblem(text, response.status === 422);
  } catch (error) {
    showProblem("The server cannot be reached. Is it still running?", false);
  }
  return null;
}

// --- Text fields ---

const changed = new Set(); // fields changed since the last send
const refused = new Set(); // fields the server refused last time
let timer = null;
// One send at a time, so that changes arrive in the order they were made.
let sending = Promise.resolve();

textForm.addEventListener("input", (event) => {
  changed.add(event.target.name);
  if (timer === null) timer = setTimeout(sendChanges, DELAY_MS);
});

// The cursor left a field: send now rather than wait.
textForm.addEventListener("focusout", () => sendChanges(false));

// Leaving the page: send what is left.
window.addEventListener("pagehide", () => sendChanges(true));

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
  const body = new URLSearchParams();
  for (const name of names) body.append(name, textForm.elements[name].value);
  sending = sending.then(async () => {
    const answer = await send(textForm.action, body, leaving);
    refused.clear();
    if (answer === null) {
      for (const name of names) refused.add(name);
    } else {
      clearProblem();
    }
  });
}

// --- Labels ---

// Listening on the document also covers forms the page receives later, such
// as the buttons that remove labels.
document.addEventListener("submit", async (event) => {
  const form = event.target.closest("form[data-replace]");
  if (!form) return;
  event.preventDefault();
  const answer = await send(form.action, new URLSearchParams(new FormData(form)), false);
  if (answer === null) return;
  document.getElementById(form.dataset.replace).innerHTML = answer;
  if (form.dataset.part === "add-label") form.reset();
  problem.classList.add("d-none");
});
