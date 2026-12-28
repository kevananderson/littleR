// Sends the changes made on the Config page in the background, without
// reloading the page. Each answer holds the page's parts as they are now.
//
// Text boxes (a type's name, the port, the code path) are sent one second
// after the first change, or when the cursor leaves the box. A refused
// change gets a red border and a message in the red box at the bottom. The
// other controls are sent at once.
//
// Type: + Add type adds one and puts the cursor in its name. Remove takes
// a type off the list; one that has requirements first asks which type to
// give them. The handle drags a type to another place in the list.
//
// Fields: + Add field adds a text field and puts the cursor in its name.
// Each field that is not fixed has a name, a format, a required switch and
// Remove. A change that loses values asks first: removing a field that has
// values, or making long text one line. Turning "required" on lists the
// requirements without a value, to confirm.
//
// Options: each select field has a subsection after Type for its options,
// edited like the types. Choosing an option as the default lists it first
// and, after a confirm, gives it to every requirement with no value.
//
// Lists and Pop-up: a check box for each field. The checked ones are shown,
// in their order here; the handle drags one to another place.
//
// Projects: its fields, options, lists and pop-up work as the requirements'
// do. Each part says whose it is in data-owner, which is sent with each
// change.
//
// Formatting: changing a field's rule first lists the values it would
// change, to confirm, or says why it cannot be set. The keyword box is sent
// like the other text boxes.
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
const fieldLists = [...document.querySelectorAll(".field-list")];
const optionParts = [...document.querySelectorAll(".option-sections")];
const checkLists = [...document.querySelectorAll(".check-list")];
const formatting = document.getElementById("formatting-rules");
const requirementRules = document.getElementById("requirement-rules");
const projectRules = document.getElementById("project-rules");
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
  const typing = (selector) => document.activeElement?.matches?.(selector);
  if (!typing(".type-name")) typeList.innerHTML = shown.types;
  // Each part's HTML in the answer, by the part's id.
  const parts = {
    "field-list": shown.fields,
    "project-field-list": shown.project_fields,
    "option-sections": shown.options,
    "project-option-sections": shown.project_options,
    "column-list": shown.columns,
    "pop-up-list": shown.pop_up,
    "project-column-list": shown.project_columns,
    "project-pop-up-list": shown.project_pop_up,
  };
  for (const part of [...fieldLists, ...optionParts, ...checkLists]) {
    // A list whose name box has the cursor keeps it.
    if (part.contains(document.activeElement) && typing(".field-name, .option-name")) continue;
    part.innerHTML = parts[part.id];
  }
  requirementRules.innerHTML = shown.requirement_rules;
  projectRules.innerHTML = shown.project_rules;
  const keyword = document.getElementById("keyword");
  if (document.activeElement !== keyword) keyword.value = shown.keyword;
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

// What a box sends, and how to know its row by its new name from then on.
function textAction(box) {
  if (box.classList.contains("type-name")) {
    const row = box.closest(".type-row");
    return { url: typeList.dataset.rename, fields: { type: row.dataset.type, name: box.value }, rename: (name) => (row.dataset.type = name) };
  }
  if (box.classList.contains("field-name")) {
    const item = box.closest(".field-item");
    const list = box.closest(".field-list");
    return { url: list.dataset.rename, fields: { owner: list.dataset.owner, field: item.dataset.field, name: box.value }, rename: (name) => (item.dataset.field = name) };
  }
  if (box.classList.contains("option-name")) {
    const row = box.closest(".option-row");
    const part = box.closest(".option-sections");
    const field = box.closest(".option-section").dataset.field;
    return { url: part.dataset.rename, fields: { owner: part.dataset.owner, field, option: row.dataset.option, name: box.value }, rename: (name) => (row.dataset.option = name) };
  }
  return { url: box.dataset.action, fields: { [box.name]: box.value } };
}

function sendText(box, leaving) {
  clearTimeout(pending.get(box));
  if (!pending.has(box)) return;
  pending.delete(box);
  const { url, fields, rename } = textAction(box);
  const task = async () => {
    const answer = await send(url, fields, leaving);
    box.classList.toggle("refused-text", answer === null);
    if (answer === null) return;
    // A renamed row is known by its new name from now on.
    if (rename && answer.name) rename(answer.name);
    show(answer);
    hideProblem();
  };
  // The page is going away, so the request cannot wait for others.
  if (leaving) task();
  else inTurn(task);
}

function isText(target) {
  return target.matches?.(".type-name, .field-name, .option-name, .config-text");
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
  const what = count === 1 ? "1 requirement is" : `${count} requirements are`;
  const others = [...typeList.querySelectorAll(".type-row")]
    .map((other) => other.dataset.type)
    .filter((other) => other !== kind)
    .map((other) => new Option(other, other));
  openDialog(`${what} of the type ${kind}. Give them another type, then remove ${kind}.`, others, typeList.dataset.remove, { type: kind });
});

// Asks which choice to give the requirements of what is removed, then sends
// the removal with the choice as `to`.
function openDialog(text, choices, url, fields) {
  removing = { url, fields };
  document.getElementById("remove-text").textContent = text;
  removeTo.replaceChildren(...choices);
  dialog.classList.remove("d-none");
  removeTo.focus();
}

function closeDialog() {
  dialog.classList.add("d-none");
  removing = null;
}

document.getElementById("remove-cancel").addEventListener("click", closeDialog);
document.getElementById("remove-confirm").addEventListener("click", () => {
  const { url, fields } = removing;
  closeDialog();
  change(url, { ...fields, to: removeTo.value });
});
dialog.addEventListener("keydown", (event) => {
  if (event.key === "Escape") closeDialog();
});

// --- Dragging ---

// Dragging a row to another place in its list: a type, a field, an option,
// or a field of the lists or the pop-up.
const LISTS = "#type-list, .field-list, .option-list, .check-list";

// The rows of a list that can be dragged.
function rowsOf(list) {
  const row = list === typeList ? ".type-row" : list.matches(".field-list") ? ".field-item" : list.matches(".option-list") ? ".option-row" : ".check-row";
  return [...list.querySelectorAll(`:scope > ${row}`)];
}

let drag = null;
const dropLine = document.createElement("div");
dropLine.className = "type-drop-line";

page.addEventListener("pointerdown", (event) => {
  const handle = event.target.closest(".type-handle");
  if (!handle || event.button !== 0) return;
  event.preventDefault();
  sendAllText(false);
  const list = handle.closest(LISTS);
  const row = rowsOf(list).find((row) => row.contains(handle));
  drag = { list, row, pointer: event.pointerId, before: undefined };
  row.classList.add("moving");
  document.body.classList.add("dragging");
});

document.addEventListener("pointermove", (event) => {
  if (!drag || event.pointerId !== drag.pointer) return;
  const rows = rowsOf(drag.list);
  // The row it would go before: the first whose middle is below the pointer.
  const before = rows.find((row) => {
    const box = row.getBoundingClientRect();
    return event.clientY < box.top + box.height / 2;
  });
  drag.before = before ?? null;
  const last = rows[rows.length - 1];
  dropLine.style.top = `${before ? before.offsetTop : last.offsetTop + last.offsetHeight}px`;
  drag.list.append(dropLine);
});

// Sends the move of a row to before another, or to the end.
function sendMove(list, row, before) {
  if (list === typeList) {
    const fields = { type: row.dataset.type };
    if (before) fields.before = before.dataset.type;
    change(typeList.dataset.move, fields);
  } else if (list.matches(".field-list")) {
    const fields = { owner: list.dataset.owner, field: row.dataset.field };
    if (before) fields.before = before.dataset.field;
    change(list.dataset.move, fields);
  } else if (list.matches(".option-list")) {
    const part = list.closest(".option-sections");
    const fields = { owner: part.dataset.owner, field: list.dataset.field, option: row.dataset.option };
    if (before) fields.before = before.dataset.option;
    change(part.dataset.move, fields);
  } else {
    list.insertBefore(row, before ?? null);
    sendChecked(list);
  }
}

function endDrag(drop) {
  if (!drag) return;
  const { list, row, before } = drag;
  drag = null;
  row.classList.remove("moving");
  document.body.classList.remove("dragging");
  dropLine.remove();
  // Not moved, or dropped where it already is.
  const next = rowsOf(list)[rowsOf(list).indexOf(row) + 1] ?? null;
  if (!drop || before === undefined || before === row || before === next) return;
  sendMove(list, row, before);
}

document.addEventListener("pointerup", (event) => {
  if (drag && event.pointerId === drag.pointer) endDrag(true);
});
document.addEventListener("pointercancel", () => endDrag(false));
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") endDrag(false);
});

// --- Fields ---

// The field of the row an element is in.
function fieldOf(element) {
  return element.closest(".field-item").dataset.field;
}

// Puts the cursor in the name box of the row with that name.
function focusName(rows, key, name, box) {
  const row = [...page.querySelectorAll(rows)].find((row) => row.dataset[key] === name);
  const input = row?.querySelector(box);
  input?.focus();
  input?.select();
}

// How one of the owners of a part is called, with its count: "1
// requirement", "2 projects".
function counted(part, count) {
  const noun = part.dataset.owner === "projects" ? "project" : "requirement";
  return count === 1 ? `1 ${noun}` : `${count} ${noun}s`;
}

// "has" or "have", for a count.
function has(count) {
  return count === 1 ? "has" : "have";
}

for (const button of document.querySelectorAll(".add-field")) {
  button.addEventListener("click", async () => {
    sendAllText(false);
    const list = document.getElementById(button.dataset.list);
    const answer = await change(list.dataset.add, { owner: list.dataset.owner });
    if (answer) focusName(`#${list.id} .field-item`, "field", answer.name, ".field-name");
  });
}

// Asks the server a question about a change, as JSON; null if it cannot.
async function preview(url, fields) {
  try {
    const response = await fetch(`${url}?${new URLSearchParams(fields)}`);
    if (response.ok) return await response.json();
    showProblem(await response.text());
  } catch (error) {
    showProblem("The server cannot be reached. Is it still running?");
  }
  return null;
}

for (const fieldList of fieldLists) {
  const owner = fieldList.dataset.owner;
  fieldList.addEventListener("change", async (event) => {
    const target = event.target;
    if (target.matches(".field-format")) {
      const field = fieldOf(target);
      const fields = { owner, field, format: target.value };
      const was = [...target.options].find((option) => option.defaultSelected)?.value;
      const answer = await preview(fieldList.dataset.formatPreview, fields);
      const joined = answer?.joined ?? 0;
      if (answer === null || (joined > 0 && !confirm(`${counted(fieldList, joined)} ${has(joined)} more than one line in ${field}. Their lines will be joined into one.\n\nThis can be undone.`))) {
        target.value = was;
        return;
      }
      change(fieldList.dataset.format, fields);
    } else if (target.matches(".field-required-switch")) {
      const field = fieldOf(target);
      if (target.checked) {
        const answer = await preview(fieldList.dataset.requiredPreview, { owner, field });
        const missing = answer?.missing ?? [];
        const shown = missing.slice(0, 20).join("\n");
        const more = missing.length > 20 ? `\n…and ${missing.length - 20} more` : "";
        if (answer === null || (missing.length > 0 && !confirm(`${counted(fieldList, missing.length)} ${has(missing.length)} no value in ${field}:\n\n${shown}${more}\n\nThey are not changed, but are reported until they have one.`))) {
          target.checked = false;
          return;
        }
      }
      change(fieldList.dataset.required, { owner, field, required: target.checked });
    }
  });

  fieldList.addEventListener("click", (event) => {
    const button = event.target.closest(".field-remove");
    if (!button) return;
    sendAllText(false);
    const item = button.closest(".field-item");
    const field = item.dataset.field;
    const count = Number(item.dataset.count);
    if (count > 0 && !confirm(`${counted(fieldList, count)} ${has(count)} a value in ${field}, which will be removed with it.\n\nThis can be undone.`)) return;
    change(fieldList.dataset.remove, { owner, field });
  });
}

// --- Options ---

for (const optionSections of optionParts) {
  const owner = optionSections.dataset.owner;
  optionSections.addEventListener("click", (event) => {
    const button = event.target.closest(".option-add, .option-remove, .option-no-default");
    if (!button) return;
    sendAllText(false);
    const section = button.closest(".option-section");
    const field = section.dataset.field;
    if (button.matches(".option-add")) {
      change(optionSections.dataset.add, { owner, field }).then((answer) => {
        if (answer) focusName(`#${optionSections.id} .option-section[data-field="${CSS.escape(field)}"] .option-row`, "option", answer.name, ".option-name");
      });
    } else if (button.matches(".option-no-default")) {
      change(optionSections.dataset.default, { owner, field, option: "" });
    } else {
      const row = button.closest(".option-row");
      const option = row.dataset.option;
      const count = Number(row.dataset.count);
      if (count === 0) {
        change(optionSections.dataset.remove, { owner, field, option });
        return;
      }
      const others = [...section.querySelectorAll(".option-row")]
        .map((other) => other.dataset.option)
        .filter((other) => other !== option)
        .map((other) => new Option(other, other));
      openDialog(`${counted(optionSections, count)} ${has(count)} ${option} in ${field}. Give them another option, or none, then remove ${option}.`, [...others, new Option("(none)", "")], optionSections.dataset.remove, { owner, field, option });
    }
  });

  // Choosing a default: the requirements or projects with no value are
  // given it, after a confirm.
  optionSections.addEventListener("change", async (event) => {
    const radio = event.target;
    if (!radio.matches(".option-default-radio")) return;
    sendAllText(false);
    const section = radio.closest(".option-section");
    const field = section.dataset.field;
    const option = radio.closest(".option-row").dataset.option;
    const undo = () => {
      for (const other of section.querySelectorAll(".option-default-radio")) other.checked = other.defaultChecked;
    };
    const answer = await preview(optionSections.dataset.preview, { owner, field });
    if (answer === null) return undo();
    const missing = answer.missing.length;
    if (missing > 0 && !confirm(`${counted(optionSections, missing)} ${has(missing)} no value in ${field}. They will be given ${option}.\n\nThis can be undone.`)) return undo();
    change(optionSections.dataset.default, { owner, field, option });
  });
}

// --- Lists and pop-up ---

// Sends the checked fields of a list, in order.
function sendChecked(list) {
  const names = rowsOf(list)
    .filter((row) => row.querySelector(".check-field").checked)
    .map((row) => ["name", row.dataset.field]);
  change(list.dataset.action, [["owner", list.dataset.owner], ...names]);
}

for (const list of checkLists) {
  list.addEventListener("change", (event) => {
    if (event.target.matches(".check-field")) sendChecked(list);
  });
}

// --- Formatting ---

// Puts the rules of a row back as the server has them.
async function showCurrent() {
  try {
    const response = await fetch(location.pathname + "/shown", { cache: "no-store" });
    if (response.ok) show(await response.json());
  } catch (error) {
    // The page keeps what it shows; the problem is shown already.
  }
}

formatting.addEventListener("change", async (event) => {
  const row = event.target.closest(".rule-row");
  if (!row) return;
  const fields = {
    table: row.dataset.table,
    field: row.dataset.field,
    case: row.querySelector(".rule-case").value,
    "no-end-punctuation": row.querySelector(".rule-end").checked,
    "dash-only": row.querySelector(".rule-dash").checked,
  };
  // List what the rule would change, to confirm.
  let preview;
  try {
    const response = await fetch(`${formatting.dataset.preview}?${new URLSearchParams(fields)}`, { cache: "no-store" });
    preview = await response.json();
  } catch (error) {
    showProblem("The server cannot be reached. Is it still running?");
    showCurrent();
    return;
  }
  if (preview.refused) {
    showProblem(preview.refused);
    showCurrent();
    return;
  }
  const changes = preview.changes;
  if (changes.length > 0) {
    const listed = changes.slice(0, 20).join("\n");
    const more = changes.length > 20 ? `\n…and ${changes.length - 20} more` : "";
    const ok = confirm(`${changes.length} value${changes.length === 1 ? "" : "s"} will change:\n\n${listed}${more}\n\nThis can be undone.`);
    if (!ok) {
      showCurrent();
      return;
    }
  }
  const answer = await change(formatting.dataset.action, fields);
  if (answer === null) showCurrent();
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
