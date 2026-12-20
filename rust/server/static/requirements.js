// The filter bar and the sorting of the Requirements page.
//
// Filter bar: the top row holds the values of the Type, Component and Labels
// columns. Clicking one moves it to the second row, in green: only the
// requirements with one of the green values of a column are shown. Clicking a
// green value turns it red: the requirements with a red value are hidden.
// Clicking a red value puts it back in the top row. In the second row the
// green values come first, then the red ones, each in the order they were
// clicked. Clear all, shown when a value is chosen, puts every chosen value
// back in the top row. The third row says the filter of each column in words,
// with each value in its own box as in the top row, and the columns are
// combined with "and". (none) stands for a requirement
// with no component, or no labels.
//
// Groups: while Ctrl (Cmd on a Mac) is held, the green or red values clicked
// in a column are put next to each other in a box, a group, which needs all of
// its values: green actor and concurrency in a group show the requirements with
// both. Releasing Ctrl ends the group, and the next Ctrl starts a new one. A
// group holds values of one color only. Ctrl-clicking a value in a group takes
// it out. A click without Ctrl on a group turns the whole group red, and the
// next one puts its values back in the top row.
//
// A value of the top row that none of the shown requirements has is grayed
// out; it can still be chosen.
//
// Sorting: the Index, Type and Component headers sort the rows by that
// column, alphabetically; clicking the same header again reverses the order.
// Equal values stay in index order, and a requirement with no value goes last
// either way.
//
// Column widths: the columns start with set widths, which the filter and the
// sort do not change. Dragging the right edge of a header changes the width of
// its column, and double-clicking it sets the starting width again.
//
// The filter, the sort and the widths are kept in this browser.
"use strict";

const SORT_KEY = "littler:sort:requirements";
const FILTER_KEY = "littler:filter:requirements";
const WIDTHS_KEY = "littler:widths:requirements";
const MIN_WIDTH = 40; // px
const COLUMNS = ["type", "component", "label"];

const rows = [...document.querySelectorAll("tbody tr[data-r]")];
const body = document.querySelector("tbody");
const sorters = [...document.querySelectorAll("button.sort")];
const noneShown = document.getElementById("none-shown");
const options = [...document.querySelectorAll(".filter-option")];
const clearAll = document.getElementById("clear-all");
const table = document.getElementById("requirements");
const cols = [...table.querySelectorAll("col")];

// ---- Filter bar ----

// The values of a row in a column; a row with no value has "" for (none).
function values(row, column) {
  if (column === "label") {
    const labels = [...row.querySelectorAll(".label-badge")].map((badge) => badge.textContent);
    return labels.length ? labels : [""];
  }
  return [row.dataset[column]];
}

const isChosen = (option) => option.classList.contains("include") || option.classList.contains("exclude");
const stateOf = (element) => (element.classList.contains("exclude") ? "exclude" : "include");
const chosenBox = (column) => document.getElementById("chosen-" + column);

// The terms of a column with the given state, in their order: each is the
// list of values of a single value or of a group.
function terms(column, state) {
  return [...chosenBox(column).children]
    .filter((element) => element.classList.contains(state))
    .map((element) =>
      element.classList.contains("filter-group")
        ? [...element.children].map((option) => option.dataset.value)
        : [element.dataset.value],
    );
}

// The words of a filter are a list of parts: text, and boxes for the values.

// "a", "( a or b )", "( a, b, or c )", and likewise with "and"; each item is
// a list of parts. The parentheses are kept apart from the boxes by a space.
function list(items, word) {
  if (items.length === 1) return items[0];
  if (items.length === 2) return ["( ", ...items[0], ` ${word} `, ...items[1], " )"];
  const head = items.slice(0, -1).flatMap((item, index) => (index ? [", ", ...item] : item));
  return ["( ", ...head, `, ${word} `, ...items[items.length - 1], " )"];
}

// A value in its own box, as in the top row, but not clickable.
function box(column, value) {
  const option = options.find((o) => o.dataset.column === column && o.dataset.value === value);
  const shown = document.createElement("span");
  shown.className = option.className;
  shown.classList.remove("filter-option", "include", "exclude", "unavailable");
  const style = option.getAttribute("style");
  if (style) shown.setAttribute("style", style);
  shown.textContent = option.textContent;
  return shown;
}

function termParts(column, term) {
  const boxes = term.map((value) => [box(column, value)]);
  return term.length === 1 ? boxes[0] : list(boxes, "and");
}

function english(column, include, exclude) {
  const parts = [];
  if (include.length) parts.push(list(include.map((term) => termParts(column, term)), "or"));
  if (exclude.length) parts.push(["not ", ...list(exclude.map((term) => termParts(column, term)), "or")]);
  return parts.flatMap((part, index) => (index ? [" and ", ...part] : part));
}

// Whether a row with the given values has every value of a term.
const matches = (has, term) => term.every((value) => has.includes(value));

// Shows the rows that pass the filter of every column, and says the filter.
function applyFilter() {
  const filters = COLUMNS.map((column) => {
    const include = terms(column, "include");
    const exclude = terms(column, "exclude");
    document.getElementById("english-" + column).replaceChildren(...english(column, include, exclude));
    return { column, include, exclude };
  });
  // The values of the shown requirements, for each column.
  const present = Object.fromEntries(COLUMNS.map((column) => [column, new Set()]));
  let count = 0;
  for (const row of rows) {
    const visible = filters.every(({ column, include, exclude }) => {
      const has = values(row, column);
      if (include.length && !include.some((term) => matches(has, term))) return false;
      return !exclude.some((term) => matches(has, term));
    });
    row.classList.toggle("d-none", !visible);
    if (visible) {
      count++;
      for (const column of COLUMNS) {
        for (const value of values(row, column)) present[column].add(value);
      }
    }
  }
  for (const option of options) {
    const missing = !isChosen(option) && !present[option.dataset.column].has(option.dataset.value);
    option.classList.toggle("unavailable", missing);
  }
  noneShown.classList.toggle("d-none", count > 0 || rows.length === 0);
  clearAll.classList.toggle("d-none", !options.some(isChosen));
  arrange();
}

function saveFilter() {
  const saved = COLUMNS.flatMap((column) =>
    [...chosenBox(column).children].map((element) => ({
      column,
      state: stateOf(element),
      values: element.classList.contains("filter-group")
        ? [...element.children].map((option) => option.dataset.value)
        : [element.dataset.value],
    })),
  );
  localStorage.setItem(FILTER_KEY, JSON.stringify(saved));
}

// Puts a single value or a group in the second row of its column: a green one
// after the other green ones, a red one after every other.
function place(element, column, state) {
  element.classList.remove("include", "exclude");
  element.classList.add(state);
  const box = chosenBox(column);
  const firstRed = state === "include" ? box.querySelector(":scope > .exclude") : null;
  box.insertBefore(element, firstRed);
}

// Puts a value back in the top row, in its place.
function unchoose(option) {
  option.classList.remove("include", "exclude");
  const box = document.getElementById("filter-" + option.dataset.column);
  const order = Number(option.dataset.order);
  const after = [...box.children].find((other) => Number(other.dataset.order) > order);
  box.insertBefore(option, after ?? null);
}

// ---- Groups ----

// The group being made while Ctrl is held.
let currentGroup = null;

function newGroup(column, state) {
  const group = document.createElement("span");
  group.className = "filter-group " + state;
  group.dataset.column = column;
  group.title = "Needs all of these values";
  // A click on the box itself, not on a value, acts on the group too.
  group.addEventListener("click", (event) => {
    if (event.target === group && !(event.ctrlKey || event.metaKey)) clickGroup(group);
  });
  return group;
}

// Takes a group apart when it holds one value or none, leaving the value in
// its place.
function dissolveIfSmall(group) {
  if (group === currentGroup && group.children.length > 0) return;
  if (group.children.length > 1) return;
  if (group.firstElementChild) group.before(group.firstElementChild);
  group.remove();
  if (group === currentGroup) currentGroup = null;
}

// Ends the group being made.
function endGroup() {
  const group = currentGroup;
  currentGroup = null;
  if (group) {
    dissolveIfSmall(group);
    saveFilter();
    applyFilter();
  }
}

// A click without Ctrl on a group: green turns red, red goes back to the top
// row.
function clickGroup(group) {
  if (group === currentGroup) currentGroup = null;
  if (group.classList.contains("include")) {
    for (const option of group.children) option.classList.replace("include", "exclude");
    place(group, group.dataset.column, "exclude");
  } else {
    for (const option of [...group.children]) unchoose(option);
    group.remove();
  }
  saveFilter();
  applyFilter();
}

// A click with Ctrl on a chosen value: it joins the group being made, or
// leaves the group it is in.
function ctrlClick(option) {
  const group = option.parentElement.classList.contains("filter-group") ? option.parentElement : null;
  if (group) {
    group.after(option);
    dissolveIfSmall(group);
  } else {
    const column = option.dataset.column;
    const state = stateOf(option);
    if (currentGroup && (currentGroup.dataset.column !== column || !currentGroup.classList.contains(state))) {
      const done = currentGroup;
      currentGroup = null;
      dissolveIfSmall(done);
    }
    if (!currentGroup) {
      currentGroup = newGroup(column, state);
      option.before(currentGroup);
    }
    currentGroup.append(option);
  }
  saveFilter();
  applyFilter();
}

document.addEventListener("keyup", (event) => {
  if (event.key === "Control" || event.key === "Meta") endGroup();
});
window.addEventListener("blur", endGroup);

// ---- Clicks ----

function click(option, event) {
  const group = option.parentElement.classList.contains("filter-group") ? option.parentElement : null;
  if (isChosen(option) && (event.ctrlKey || event.metaKey)) return ctrlClick(option);
  if (group) return clickGroup(group);
  if (option.classList.contains("include")) {
    option.classList.replace("include", "exclude");
    place(option, option.dataset.column, "exclude");
  } else if (option.classList.contains("exclude")) {
    unchoose(option);
  } else {
    place(option, option.dataset.column, "include");
  }
  saveFilter();
  applyFilter();
}

for (const option of options) option.addEventListener("click", (event) => click(option, event));

clearAll.addEventListener("click", () => {
  currentGroup = null;
  for (const option of options.filter(isChosen)) unchoose(option);
  for (const group of document.querySelectorAll(".filter-group")) group.remove();
  saveFilter();
  applyFilter();
});

// The saved choices; a value no requirement has any more is left out.
function loadFilter() {
  let saved = [];
  try {
    saved = JSON.parse(localStorage.getItem(FILTER_KEY));
  } catch {
    // Nothing chosen.
  }
  if (!Array.isArray(saved)) return;
  for (const entry of saved) {
    const column = entry?.column;
    const state = entry?.state === "exclude" ? "exclude" : "include";
    // Older saves held one value each.
    const wanted = Array.isArray(entry?.values) ? entry.values : [entry?.value];
    const found = wanted
      .map((value) => options.find((o) => o.dataset.column === column && o.dataset.value === value))
      .filter((option) => option && !isChosen(option));
    if (found.length === 0) continue;
    for (const option of found) option.classList.add(state);
    if (found.length === 1) {
      place(found[0], column, state);
    } else {
      const group = newGroup(column, state);
      group.append(...found);
      place(group, column, state);
    }
  }
}

// ---- Sorting ----

// The sort shown: the column, as the data name of the rows, and the direction.
let sort = { column: "r", descending: false };
// The rows in the order of the sort.
let ordered = rows;

// Puts the rows in the order of the sort, the hidden ones after the others so
// that the stripes of the table stay even.
function arrange() {
  const hidden = (row) => row.classList.contains("d-none");
  body.append(...ordered.filter((row) => !hidden(row)), ...ordered.filter(hidden));
}

function loadSort() {
  try {
    const saved = JSON.parse(localStorage.getItem(SORT_KEY));
    if (sorters.some((button) => button.dataset.sort === saved?.column)) {
      sort = { column: saved.column, descending: saved.descending === true };
    }
  } catch {
    // Keep the default.
  }
}

// Orders the rows by the sort, and marks its header.
function applySort() {
  const compare = new Intl.Collator(undefined, { sensitivity: "base" }).compare;
  ordered = [...rows].sort((a, b) => {
    const x = a.dataset[sort.column];
    const y = b.dataset[sort.column];
    if (!x !== !y) return x ? -1 : 1; // no value goes last
    const by = compare(x, y);
    if (by !== 0) return sort.descending ? -by : by;
    return compare(a.dataset.r, b.dataset.r);
  });
  arrange();
  for (const button of sorters) {
    const active = button.dataset.sort === sort.column;
    const header = button.closest("th");
    if (active) {
      header.setAttribute("aria-sort", sort.descending ? "descending" : "ascending");
    } else {
      header.removeAttribute("aria-sort");
    }
    button.querySelector(".sort-arrow").textContent = active ? (sort.descending ? "▼" : "▲") : "";
  }
}

for (const button of sorters) {
  button.addEventListener("click", () => {
    const column = button.dataset.sort;
    sort = { column, descending: sort.column === column && !sort.descending };
    localStorage.setItem(SORT_KEY, JSON.stringify(sort));
    applySort();
  });
}

// ---- Column widths ----

// The starting width of each column, in pixels.
const startWidths = cols.map((col) => parseFloat(getComputedStyle(col).width));

function setWidth(index, width) {
  cols[index].style.width = Math.max(MIN_WIDTH, Math.round(width)) + "px";
}

// The table is as wide as its columns.
function fitTable() {
  const total = cols.reduce((sum, col) => sum + parseFloat(col.style.width), 0);
  table.style.width = total + "px";
}

function saveWidths() {
  const widths = Object.fromEntries(cols.map((col) => [col.dataset.column, parseFloat(col.style.width)]));
  localStorage.setItem(WIDTHS_KEY, JSON.stringify(widths));
}

function loadWidths() {
  let saved = {};
  try {
    saved = JSON.parse(localStorage.getItem(WIDTHS_KEY)) ?? {};
  } catch {
    // Keep the starting widths.
  }
  cols.forEach((col, index) => {
    const width = Number(saved[col.dataset.column]);
    setWidth(index, width > 0 ? width : startWidths[index]);
  });
  fitTable();
}

const handles = [...table.querySelectorAll("th .resize")];
handles.forEach((handle, index) => {
  handle.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    const startX = event.clientX;
    const start = parseFloat(cols[index].style.width);
    handle.classList.add("dragging");
    handle.setPointerCapture(event.pointerId);
    const move = (e) => {
      setWidth(index, start + e.clientX - startX);
      fitTable();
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
  // A click on the edge does not sort the column.
  handle.addEventListener("click", (event) => event.stopPropagation());
  handle.addEventListener("dblclick", () => {
    setWidth(index, startWidths[index]);
    fitTable();
    saveWidths();
  });
});

loadWidths();
loadSort();
applySort();
loadFilter();
applyFilter();
