// The sorting and the column widths of the Requirements page.
//
// The filter bar is set up by filter.js.
//
// Sorting: the Index header, and those of the type, the component and the
// select fields, sort the rows by that column, alphabetically, from the
// value each row has in the data attribute named after the column; clicking the same header again reverses the order.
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

const rows = [...document.querySelectorAll("tbody tr[data-r]")];
const body = document.querySelector("tbody");
const sorters = [...document.querySelectorAll("button.sort")];
const table = document.getElementById("requirements");
const cols = [...table.querySelectorAll("col")];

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
    const x = a.getAttribute(`data-${sort.column}`) ?? "";
    const y = b.getAttribute(`data-${sort.column}`) ?? "";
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
setupFilterBar({ key: FILTER_KEY, getRows: () => rows, afterApply: arrange });
