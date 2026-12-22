// The page for creating a requirement.
//
// Create stays grayed out until the requirement text, the one required field,
// is typed. Labels are added and removed as on the requirement page, but kept
// in the page until Create sends them with the rest of the form. Create
// sends the form, and the page then goes to the new requirement's page. If
// the server refuses it, the problem is shown and the form stays as it is.
"use strict";

const EDIT_HEADER = { "x-littler-edit": "1" };

const form = document.getElementById("new-requirement");
const create = document.getElementById("create");
const problem = document.getElementById("problem");
const typeSelect = form.elements.type;
const requirementText = form.elements.requirement;
const labelsBox = document.getElementById("labels");
const addLabel = document.getElementById("add-label");
const newLabel = document.getElementById("new-label");

// --- Create ---

function checkCreate() {
  create.disabled = !requirementText.value.trim();
}

requirementText.addEventListener("input", checkCreate);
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
  const body = new URLSearchParams(new FormData(form));
  // Labels are on one line each, so a line break separates them.
  body.set("labels", labels.join("\n"));
  try {
    const response = await fetch(form.action, { method: "POST", headers: EDIT_HEADER, body });
    const text = await response.text();
    if (response.ok) {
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
      });
      badge.append(remove);
      return badge;
    }),
  );
}

addLabel.addEventListener("submit", (event) => {
  event.preventDefault();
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
});
