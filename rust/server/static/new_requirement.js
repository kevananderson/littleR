// The page for creating a requirement.
//
// Create stays grayed out until every required field (`data-required`),
// such as the requirement text, is filled in. The boxes are laid out in the
// order of the config, outside the form but belonging to it (their `form`
// attribute), so the labels can come between them. Labels are added and removed as on the requirement page, but kept
// in the page until Create sends them with the rest of the form. Create
// sends the form, and the page then goes to the new requirement's page. If
// the server refuses it, the problem is shown and the form stays as it is.
//
// Draft: everything typed is kept in the browser as it is typed, shared by
// every tab, so the page can be left and come back to. The draft belongs to
// one run of the server (the form's `data-run`): one from an earlier run is
// dropped. It is deleted once the server has created the requirement.
"use strict";

const DRAFT_KEY = "littler:new-requirement";

const EDIT_HEADER = { "x-littler-edit": "1" };

const form = document.getElementById("new-requirement");
const create = document.getElementById("create");
const problem = document.getElementById("problem");
const typeSelect = form.elements.type;
const required = [...form.elements].filter((box) => box.hasAttribute("data-required"));
const labelsBox = document.getElementById("labels");
const addLabel = document.getElementById("add-label");
const newLabel = document.getElementById("new-label");

// --- Create ---

function checkCreate() {
  create.disabled = required.some((box) => !box.value.trim());
}

document.addEventListener("input", (event) => {
  if (event.target.form === form) checkCreate();
});
document.addEventListener("change", (event) => {
  if (event.target.form === form) checkCreate();
});
// The browser may have filled the form in again, going back to the page.
checkCreate();

// The box takes the color of the type chosen, as each choice in it has.
typeSelect.addEventListener("change", () => {
  typeSelect.style.backgroundColor = typeSelect.selectedOptions[0]?.style.backgroundColor || "";
});

let sending = false;

form.addEventListener("submit", async (event) => {
  event.preventDefault();
  // Only the Create button creates: Enter in a one-line box does nothing.
  if (event.submitter !== create || create.disabled || sending) return;
  sending = true;
  // Short indexes are written in full before the form is sent.
  for (const box of form.elements) {
    if (box.hasAttribute("data-indexes")) window.littlerExpandNow?.(box);
  }
  const body = new URLSearchParams(new FormData(form));
  // Labels are on one line each, so a line break separates them.
  body.set("labels", labels.join("\n"));
  try {
    const response = await fetch(form.action, { method: "POST", headers: EDIT_HEADER, body });
    const text = await response.text();
    if (response.ok) {
      forgetDraft();
      location.href = `/requirement/${text}`;
      return;
    }
    showProblem(text);
  } catch (error) {
    showProblem("The server cannot be reached. Is it still running?");
  }
  sending = false;
});

function showProblem(message) {
  problem.textContent = message;
  problem.classList.remove("d-none");
}

function clearProblem() {
  problem.classList.add("d-none");
}

// --- Labels ---

let labels = [];

function showLabels() {
  if (labels.length === 0) {
    const none = document.createElement("span");
    none.className = "text-body-secondary";
    none.textContent = "No labels.";
    labelsBox.replaceChildren(none);
    return;
  }
  labelsBox.replaceChildren(
    ...labels.map((label) => {
      const badge = document.createElement("span");
      badge.className = "badge label-badge me-1";
      badge.textContent = label;
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "btn-close btn-close-white ms-1";
      remove.style.fontSize = "0.6em";
      remove.setAttribute("aria-label", `Remove ${label}`);
      remove.addEventListener("click", () => {
        labels = labels.filter((other) => other !== label);
        showLabels();
        saveDraft();
      });
      badge.append(remove);
      return badge;
    }),
  );
}

addLabel.addEventListener("submit", (event) => {
  event.preventDefault();
  window.littlerExpandNow?.(newLabel);
  const label = newLabel.value.trim();
  if (!label) {
    showProblem("Type a label to add.");
    return;
  }
  if (labels.includes(label)) {
    showProblem("The requirement already has this label.");
    return;
  }
  clearProblem();
  labels = [...labels, label].sort();
  addLabel.reset();
  showLabels();
  saveDraft();
});

// --- Draft ---

function saveDraft() {
  const draft = {
    run: form.dataset.run,
    fields: Object.fromEntries(new FormData(form)),
    labels,
    newLabel: newLabel.value,
  };
  try {
    localStorage.setItem(DRAFT_KEY, JSON.stringify(draft));
  } catch (error) {
    // Storage may be turned off; the draft then lasts until the page closes.
  }
}

function forgetDraft() {
  try {
    localStorage.removeItem(DRAFT_KEY);
  } catch (error) {
    // Nothing was kept.
  }
}

function restoreDraft() {
  let draft = null;
  try {
    draft = JSON.parse(localStorage.getItem(DRAFT_KEY));
  } catch (error) {
    draft = null;
  }
  if (!draft) return;
  if (draft.run !== form.dataset.run) {
    forgetDraft();
    return;
  }
  for (const [name, value] of Object.entries(draft.fields ?? {})) {
    const field = form.elements[name];
    // A type no longer configured is not a choice any more.
    if (field && !(field.tagName === "SELECT" && ![...field.options].some((o) => o.value === value))) {
      field.value = value;
    }
  }
  labels = Array.isArray(draft.labels) ? draft.labels : [];
  newLabel.value = draft.newLabel ?? "";
  typeSelect.dispatchEvent(new Event("change"));
  showLabels();
  checkCreate();
  window.littlerShowLinks?.();
}

for (const type of ["input", "change"]) {
  document.addEventListener(type, (event) => {
    if (event.target.form === form) saveDraft();
  });
}
newLabel.addEventListener("input", saveDraft);
// A draft from another tab of this run shows when the page is opened.
restoreDraft();
