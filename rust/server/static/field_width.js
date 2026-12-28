// The text and long text boxes of the editing pages share one width, set by
// the CSS variable --text-width. Dragging the right edge of any of them
// changes it for all of them, and the width is kept in this browser for
// every editing page. A long text box can also be made taller, on its own;
// its height is not kept.
"use strict";

(() => {
  const KEY = "littler:text-width";
  const root = document.documentElement;
  const saved = localStorage.getItem(KEY);
  if (saved) root.style.setProperty("--text-width", saved);

  const boxes = [...document.querySelectorAll(".text-size")];
  // Dragging gives the box a width of its own; it becomes every box's.
  const observer = new ResizeObserver(() => {
    for (const box of boxes) {
      const width = box.style.width;
      if (!width) continue;
      box.style.width = "";
      root.style.setProperty("--text-width", width);
      localStorage.setItem(KEY, width);
    }
  });
  for (const box of boxes) observer.observe(box);
})();
