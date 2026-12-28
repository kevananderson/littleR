// Indexes typed in the boxes of an editing page.
//
// A box with `data-indexes` writes each short index in full as soon as the
// word ends: `r12` becomes `r00000012`, and with `data-indexes="rp"` `p12`
// becomes `p000012`. The word still being typed, just before the cursor, is
// left until it ends. `window.littlerExpandNow(box)` writes them all in full,
// for a box about to be sent.
//
// The indexes written in a box are listed, in order and once each, in the
// `.index-links` element whose `data-for` is the box's id: gray boxed links
// for indexes that exist, and pale red boxes with a line through them, not
// links, for those that do not. The indexes that exist are given by
// `#known-indexes`. `window.littlerShowLinks()` lists them again, for boxes
// whose text was set by a script.
//
// A box with `data-refuse` has a red border while its text would be refused:
// `r` when it names a requirement, `p` when it names a project, `empty`
// when it is blank, and `typed-empty` when it is blank after being typed in.
// It is checked as the text changes, when the page opens, and by
// `window.littlerShowLinks()`.
//
// An index counts only as a whole word in lower case: `r` and 8 digits, or
// `p` and 6 digits.
"use strict";

(() => {
  const known = document.getElementById("known-indexes");
  const knownR = new Set((known?.dataset.r ?? "").split(" ").filter(Boolean));
  const knownP = new Set((known?.dataset.p ?? "").split(" ").filter(Boolean));
  const DIGITS = { r: 8, p: 6 };
  // A letter and digits, with no letter or digit just before or after.
  const WORD = /(?<![\p{L}\p{N}])([rp])(\d+)(?![\p{L}\p{N}])/gu;

  const boxes = [...document.querySelectorAll("[data-indexes]")];

  // The text with its short indexes written in full, but not the one ending
  // at `caret`; and where the caret is then.
  function expand(text, withP, caret) {
    let moved = 0;
    const expanded = text.replace(WORD, (word, letter, digits, at) => {
      const full = DIGITS[letter];
      if (letter === "p" && !withP) return word;
      if (digits.length >= full || Number(digits) === 0) return word;
      if (caret !== null && at + word.length === caret) return word;
      const written = letter + digits.padStart(full, "0");
      if (caret !== null && at + word.length < caret) moved += written.length - word.length;
      return written;
    });
    return { text: expanded, caret: caret === null ? null : caret + moved };
  }

  // The indexes written in the text, once each, in order.
  function indexesIn(text, withP) {
    const found = [];
    for (const [word, letter, digits] of text.matchAll(WORD)) {
      if (digits.length !== DIGITS[letter] || (letter === "p" && !withP)) continue;
      if (!found.includes(word)) found.push(word);
    }
    return found;
  }

  function linkFor(index) {
    const isR = index.startsWith("r");
    if ((isR ? knownR : knownP).has(index)) {
      const link = document.createElement("a");
      link.href = isR ? `/requirement/${index}` : `/project/${index}`;
      link.className = isR ? "badge index-badge" : "badge index-badge p-index-badge";
      link.textContent = index;
      return link;
    }
    const missing = document.createElement("span");
    missing.className = "badge index-badge index-missing";
    missing.title = isR ? "No such requirement" : "No such project";
    missing.textContent = index;
    return missing;
  }

  function withP(box) {
    return box.dataset.indexes.includes("p");
  }

  function showLinks(box) {
    const list = document.querySelector(`.index-links[data-for="${box.id}"]`);
    if (!list) return;
    list.replaceChildren(...indexesIn(box.value, withP(box)).map(linkFor));
  }

  window.littlerExpandNow = (box) => {
    if (!box?.dataset.indexes) return;
    const { text } = expand(box.value, withP(box), null);
    if (text !== box.value) box.value = text;
    showLinks(box);
  };

  const checked = [...document.querySelectorAll("[data-refuse]")];

  // Whether the text of the box would be refused, and its border red. A
  // requirement without the config's keyword (data-keyword) is red too,
  // though it is only warned about.
  function refused(box) {
    const rules = box.dataset.refuse.split(" ");
    const text = box.value;
    const blank = !text.trim();
    const found = (letter) =>
      [...text.matchAll(WORD)].some(([, l, digits]) => l === letter && digits.length === DIGITS[letter]);
    return (
      (rules.includes("r") && found("r")) ||
      (rules.includes("p") && found("p")) ||
      (rules.includes("empty") && blank) ||
      (rules.includes("typed-empty") && blank && box.dataset.typed === "yes") ||
      (Boolean(box.dataset.keyword) && !blank && !hasWord(text, box.dataset.keyword))
    );
  }

  // Whether `text` has `word` as a whole word, ignoring case.
  function hasWord(text, word) {
    const wanted = word.toLowerCase();
    return text.toLowerCase().split(/[^\p{L}\p{N}]+/u).includes(wanted);
  }

  function check(box) {
    box.classList.toggle("refused-text", refused(box));
  }

  for (const box of checked) {
    box.addEventListener("input", () => {
      box.dataset.typed = "yes";
      check(box);
    });
    check(box);
  }

  window.littlerShowLinks = () => {
    boxes.forEach(showLinks);
    checked.forEach(check);
  };

  for (const box of boxes) {
    // Listening on the box runs before the page's own listeners on its form,
    // so they see the text written in full.
    box.addEventListener("input", () => {
      const { text, caret } = expand(box.value, withP(box), box.selectionStart);
      if (text !== box.value) {
        box.value = text;
        box.setSelectionRange(caret, caret);
      }
      showLinks(box);
    });
    box.addEventListener("blur", () => window.littlerExpandNow(box));
    showLinks(box);
  }
})();
