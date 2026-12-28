// The filter bar, on the Requirements page and on the add/remove view of a
// project.
//
// The top row holds the values of each column with a filter: the type, the
// component, the labels and the select fields, as the config's columns name
// them.
// Clicking one moves it to the second row, in green: only the requirements
// with one of the green values of a column are shown. Clicking a green value
// turns it red: the requirements with a red value are hidden. Clicking a red
// value puts it back in the top row. In the second row the green values come
// first, then the red ones, each in the order they were clicked. Clear all,
// shown when a value is chosen, puts every chosen value back in the top row.
// The third row says the filter of each column in words, with each value in
// bold, and the columns are combined with "and".
// (none) stands for a requirement with no component, or no labels.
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
// out; it can still be chosen. The filter is kept in this browser.
//
// The page has the elements with the ids filter-<column>, chosen-<column> and
// english-<column> for each column, clear-all and none-shown. Each filtered
// row has its value of each column in data-<column>, and its labels as
// .label-badge.
"use strict";

// Sets up the filter bar of the page, and filters the rows.
//
// - key: where the filter is kept in this browser;
// - getRows: the rows filtered, as they are now;
// - afterApply: called after each filtering.
//
// Answers with `apply`, to filter again when the rows change.
function setupFilterBar({ key, getRows, afterApply = () => {} }) {
  const COLUMNS = [...document.querySelectorAll('.filter-box[id^="filter-"]')].map((box) =>
    box.id.slice("filter-".length),
  );
  const noneShown = document.getElementById("none-shown");
  const options = [...document.querySelectorAll(".filter-option")];
  const clearAll = document.getElementById("clear-all");

  // The values of a row in a column; a row with no value has "" for (none).
  function values(row, column) {
    if (column === "label") {
      const labels = [...row.querySelectorAll(".label-badge")].map((badge) => badge.textContent);
      return labels.length ? labels : [""];
    }
    return [row.getAttribute(`data-${column}`) ?? ""];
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

  // The words of a filter are a list of parts: text, and the values in bold.

  // "a", "( a or b )", "( a, b, or c )", and likewise with "and"; each item is
  // a list of parts. The parentheses are kept apart from the values by a space.
  function list(items, word) {
    if (items.length === 1) return items[0];
    if (items.length === 2) return ["( ", ...items[0], ` ${word} `, ...items[1], " )"];
    const head = items.slice(0, -1).flatMap((item, index) => (index ? [", ", ...item] : item));
    return ["( ", ...head, `, ${word} `, ...items[items.length - 1], " )"];
  }

  // A value as a bold word, with the text it has in the top row.
  function bold(column, value) {
    const option = options.find((o) => o.dataset.column === column && o.dataset.value === value);
    const shown = document.createElement("strong");
    shown.textContent = option.textContent;
    return shown;
  }

  function termParts(column, term) {
    const words = term.map((value) => [bold(column, value)]);
    return term.length === 1 ? words[0] : list(words, "and");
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
    const rows = getRows();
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
    afterApply();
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
    localStorage.setItem(key, JSON.stringify(saved));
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
      saved = JSON.parse(localStorage.getItem(key));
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

  loadFilter();
  applyFilter();
  return { apply: applyFilter };
}
