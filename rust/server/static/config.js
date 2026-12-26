// Sends the changes made on the Config page in the background, without
// reloading the page. Each answer holds the page's parts as they are now.
//
// Text boxes (a type's name, the port, the code path) are sent one second
// after the first change, or when the cursor leaves the box. A refused
// change gets a red border and a message in the red box at the bottom. The
// other controls are sent at once.
//
// Types: + Add type adds one and puts the cursor in its name. Remove takes
// a type off the list; one that has requirements first asks which type to
// give them. The handle drags a type to another place in the list.
//
// Labels: turning a rule on first lists the labels it would change, to
// confirm.
//
// The second menu leads to each section, and underlines the section at the
// top of the page as it scrolls.
//
// Ctrl+Z (Cmd+Z on a Mac) undoes the latest change made on this page, and
// Ctrl+Shift+Z (Cmd+Shift+Z) redoes it, everywhere on the page.
"use strict";

const EDIT_HEADER = { "x-littler-edit": "1" };
const DELAY_MS = 1000;
const NOTE_MS = 3000;

const page = document.getElementById("config");
const typeList = document.getElementById("type-list");
const labelRules = document.getElementById("label-rules");
const problem = document.getElementById("problem");
const problemText = document.getElementById("problem-text");

// --- Messages ---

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

function showNote(message) {
  clearTimeout(noteTimer);
  problemText.textContent = message;
  problem.classList.replace("alert-danger", "alert-secondary");
  problem.classList.remove("d-none");
  noteTimer = setTimeout(hideProblem, NOTE_MS);
}

document.getElementById("problem-close").addEventListener("click", hideProblem);

// --- Sending ---

// Requests sent and not yet answered.
let unanswered = 0;

// Sends a form body. Returns the answer, or null if it was refused, in
// which case the problem is shown.
async function send(url, fields, keepalive) {
  unanswered++;
  try {
    const response = await fetch(url, {
      method: "POST",
      headers: EDIT_HEADER,
      body: new URLSearchParams(fields ?? {}),
      keepalive,
    });
    const text = await response.text();
    if (response.ok) return JSON.parse(text);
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
  return sending;
}

// Shows the page's parts as the server answered them. The box the cursor is
// in keeps what is typed in it.
function show(shown) {
  const typing = document.activeElement?.closest?.(".type-name");
  if (!typing) typeList.innerHTML = shown.types;
  labelRules.elements["lower-case"].checked = shown.lower_case;
  labelRules.elements["dash-only"].checked = shown.dash_only;
  const port = document.getElementById("port");
  if (document.activeElement !== port) port.value = shown.port;
  const codePath = document.getElementById("code-path");
  if (document.activeElement !== codePath) codePath.value = shown.code_path;
  document.getElementById("code-path-missing").classList.toggle("d-none", !shown.code_path_missing);
  // This page's own changes are not news to it (watch.js).
  const bar = document.getElementById("crumbs");
  if (bar) bar.dataset.config = shown.stamp;
}

// Sends a change, and shows the answer. Returns the answer, or null.
function change(url, fields) {
  return inTurn(async () => {
    const answer = await send(url, fields, false);
    if (answer === null) return null;
    show(answer);
    hideProblem();
    return answer;
  });
}

// --- Text boxes ---

// Each box with a change not sent yet, and its timer.
const pending = new Map();

function textAction(box) {
  if (box.classList.contains("type-name")) {
    const row = box.closest(".type-row");
    return { url: typeList.dataset.rename, fields: { type: row.dataset.type, name: box.value }, row };
  }
  return { url: box.dataset.action, fields: { [box.name]: box.value } };
}

function sendText(box, leaving) {
  clearTimeout(pending.get(box));
  if (!pending.has(box)) return;
  pending.delete(box);
  const { url, fields, row } = textAction(box);
  const task = async () => {
    const answer = await send(url, fields, leaving);
    box.classList.toggle("refused-text", answer === null);
    if (answer === null) return;
    // A renamed type is known by its new name from now on.
    if (row && answer.name) row.dataset.type = answer.name;
    show(answer);
    hideProblem();
  };
  // The page is going away, so the request cannot wait for others.
  if (leaving) task();
  else inTurn(task);
}

function isText(target) {
  return target.matches?.(".type-name, .config-text");
}

page.addEventListener("input", (event) => {
  if (!isText(event.target)) return;
  const box = event.target;
  if (!pending.has(box)) pending.set(box, setTimeout(() => sendText(box, false), DELAY_MS));
});

// The cursor left a box: send now rather than wait.
page.addEventListener("focusout", (event) => {
  if (isText(event.target)) sendText(event.target, false);
});

// Enter in a box sends it.
page.addEventListener("keydown", (event) => {
  if (event.key === "Enter" && isText(event.target)) {
    event.preventDefault();
    sendText(event.target, false);
  }
});

function sendAllText(leaving) {
  for (const box of [...pending.keys()]) sendText(box, leaving);
}

window.littlerFlush = () => {
  sendAllText(false);
  return sending;
};

// Leaving the page: send what is left, and tell the next page if changes
// are still on their way.
window.addEventListener("pagehide", () => {
  sendAllText(true);
  if (unanswered > 0) window.littlerLeftWithChanges?.();
});

// --- Types ---

document.getElementById("add-type").addEventListener("click", async () => {
  sendAllText(false);
  const answer = await change(typeList.dataset.add);
  if (!answer) return;
  const row = [...typeList.querySelectorAll(".type-row")].find((r) => r.dataset.type === answer.name);
  const box = row?.querySelector(".type-name");
  box?.focus();
  box?.select();
});

typeList.addEventListener("change", (event) => {
  const select = event.target.closest(".type-color");
  if (!select) return;
  const row = select.closest(".type-row");
  row.querySelector(".type-swatch").style.backgroundColor = select.value;
  change(typeList.dataset.color, { type: row.dataset.type, color: select.value });
});

// Removing: a type with requirements first asks which type to give them.
const dialog = document.getElementById("remove-dialog");
const removeTo = document.getElementById("remove-to");
let removing = null;

typeList.addEventListener("click", (event) => {
  const button = event.target.closest(".type-remove");
  if (!button) return;
  sendAllText(false);
  const row = button.closest(".type-row");
  const kind = row.dataset.type;
  const count = Number(row.dataset.count);
  if (count === 0) {
    change(typeList.dataset.remove, { type: kind });
    return;
  }
  removing = kind;
  const what = count === 1 ? "1 requirement is" : `${count} requirements are`;
  document.getElementById("remove-text").textContent = `${what} of the type ${kind}. Give them another type, then remove ${kind}.`;
  removeTo.replaceChildren(
    ...[...typeList.querySelectorAll(".type-row")]
      .map((other) => other.dataset.type)
      .filter((other) => other !== kind)
      .map((other) => new Option(other, other)),
  );
  dialog.classList.remove("d-none");
  removeTo.focus();
});

function closeDialog() {
  dialog.classList.add("d-none");
  removing = null;
}

document.getElementById("remove-cancel").addEventListener("click", closeDialog);
document.getElementById("remove-confirm").addEventListener("click", () => {
  const fields = { type: removing, to: removeTo.value };
  closeDialog();
  change(typeList.dataset.remove, fields);
});
dialog.addEventListener("keydown", (event) => {
  if (event.key === "Escape") closeDialog();
});

// Dragging a type to another place in the list.
let drag = null;
const dropLine = document.createElement("div");
dropLine.className = "type-drop-line";

typeList.addEventListener("pointerdown", (event) => {
  const handle = event.target.closest(".type-handle");
  if (!handle || event.button !== 0) return;
  event.preventDefault();
  sendAllText(false);
  const row = handle.closest(".type-row");
  drag = { row, pointer: event.pointerId, before: undefined };
  row.classList.add("moving");
  document.body.classList.add("dragging");
});

document.addEventListener("pointermove", (event) => {
  if (!drag || event.pointerId !== drag.pointer) return;
  const rows = [...typeList.querySelectorAll(".type-row")];
  // The row the type would go before: the first whose middle is below the pointer.
  const before = rows.find((row) => {
    const box = row.getBoundingClientRect();
    return event.clientY < box.top + box.height / 2;
  });
  drag.before = before ?? null;
  const last = rows[rows.length - 1];
  dropLine.style.top = `${before ? before.offsetTop : last.offsetTop + last.offsetHeight}px`;
  typeList.append(dropLine);
});

function endDrag(drop) {
  if (!drag) return;
  const { row, before } = drag;
  drag = null;
  row.classList.remove("moving");
  document.body.classList.remove("dragging");
  dropLine.remove();
  // Not moved, or dropped where it already is.
  if (!drop || before === undefined || before === row || before === row.nextElementSibling) return;
  const fields = { type: row.dataset.type };
  if (before) fields.before = before.dataset.type;
  change(typeList.dataset.move, fields);
}

document.addEventListener("pointerup", (event) => {
  if (drag && event.pointerId === drag.pointer) endDrag(true);
});
document.addEventListener("pointercancel", () => endDrag(false));
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") endDrag(false);
});

// --- Labels ---

labelRules.addEventListener("change", async (event) => {
  const box = event.target;
  const fields = {
    "lower-case": labelRules.elements["lower-case"].checked,
    "dash-only": labelRules.elements["dash-only"].checked,
  };
  if (box.checked) {
    // Turning a rule on: list what it would change, to confirm.
    let changes = [];
    try {
      const response = await fetch(`${labelRules.dataset.preview}?${new URLSearchParams(fields)}`);
      changes = (await response.json()).changes;
    } catch (error) {
      showProblem("The server cannot be reached. Is it still running?");
      box.checked = false;
      return;
    }
    if (changes.length > 0) {
      const shown = changes.slice(0, 20).join("\n");
      const more = changes.length > 20 ? `\n…and ${changes.length - 20} more` : "";
      const ok = confirm(`${changes.length} label${changes.length === 1 ? "" : "s"} will change:\n\n${shown}${more}\n\nThis can be undone.`);
      if (!ok) {
        box.checked = false;
        return;
      }
    }
  }
  change(labelRules.dataset.action, fields);
});

// --- Second menu ---

const sectionLinks = [...document.querySelectorAll("#config-sections .nav-link")];
const sections = sectionLinks.map((link) => document.querySelector(link.getAttribute("href")));

// The section whose link was clicked last, for when the page cannot scroll
// far enough to put it at the top. The page scrolls there smoothly, so it is
// kept until the user scrolls the page some other way.
let chosen = null;
sectionLinks.forEach((link, i) =>
  link.addEventListener("click", () => {
    chosen = i;
    markSection();
  }),
);
for (const type of ["wheel", "touchstart", "keydown", "pointerdown"]) {
  window.addEventListener(type, () => (chosen = null), { passive: true });
}

// Underline the section at the top of the page: the last one whose top is
// just below the menus or above. Once the page is scrolled to the end, the
// sections near the end cannot reach the top: then the one whose link was
// clicked is underlined, or else the last one.
function markSection() {
  const menus = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--menu-height")) || 0;
  const line = menus + 32;
  let current = 0;
  sections.forEach((section, i) => {
    if (section.getBoundingClientRect().top <= line) current = i;
  });
  const atEnd = window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2;
  if (atEnd) current = chosen ?? sections.length - 1;
  sectionLinks.forEach((link, i) => {
    link.classList.toggle("active", i === current);
    if (i === current) link.setAttribute("aria-current", "true");
    else link.removeAttribute("aria-current");
  });
}

window.addEventListener("scroll", markSection, { passive: true });
window.addEventListener("resize", markSection);
markSection();

// --- Undo and redo ---

document.addEventListener("keydown", (event) => {
  if (!(event.ctrlKey || event.metaKey) || event.altKey || event.key.toLowerCase() !== "z") return;
  event.preventDefault();
  sendAllText(false);
  const url = event.shiftKey ? page.dataset.redo : page.dataset.undo;
  inTurn(async () => {
    const answer = await send(url, null, false);
    if (answer === null) return;
    if (answer.shown) {
      // An undo replaces what is in the boxes too.
      document.activeElement?.blur?.();
      pending.clear();
      show(answer.shown);
    }
    showNote(answer.note);
  });
});
