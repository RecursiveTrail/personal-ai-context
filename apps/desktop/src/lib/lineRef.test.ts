import { describe, expect, it } from "vitest";
import { formatLineRef, lineRangeFromSelection, lineRangeFromSourceLines } from "./lineRef";

describe("formatLineRef", () => {
  it("formats a range and a single line", () => {
    expect(formatLineRef("src/a.ts", 12, 34)).toBe("src/a.ts:12-34");
    expect(formatLineRef("src/a.ts", 12, 12)).toBe("src/a.ts:12");
  });

  it("normalizes slashes and swaps inverted ranges", () => {
    expect(formatLineRef("src\\a.ts", 34, 12)).toBe("src/a.ts:12-34");
  });
});

describe("lineRangeFromSelection", () => {
  it("maps selection endpoints to 1-based line numbers via .fileCodeLine", () => {
    const root = document.createElement("div");
    root.innerHTML = `
      <div class="fileCodeLine"><span class="fileCodeText">one</span></div>
      <div class="fileCodeLine"><span class="fileCodeText">two</span></div>
      <div class="fileCodeLine"><span class="fileCodeText">three</span></div>
    `;
    // jsdom Selection.addRange ignores ranges on detached nodes
    document.body.appendChild(root);
    const t0 = root.querySelectorAll(".fileCodeText")[0].firstChild!;
    const t2 = root.querySelectorAll(".fileCodeText")[2].firstChild!;
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    const range = document.createRange();
    range.setStart(t0, 0);
    range.setEnd(t2, 2);
    sel.addRange(range);
    expect(lineRangeFromSelection(root, sel)).toEqual({ start: 1, end: 3 });
    sel.removeAllRanges();
    expect(lineRangeFromSelection(root, sel)).toBeNull();
    root.remove();
  });
});

describe("lineRangeFromSourceLines", () => {
  it("reads approximate source lines from data-source-line", () => {
    const root = document.createElement("div");
    root.innerHTML = `
      <p data-source-line="3" data-source-line-end="3">Hello</p>
      <p data-source-line="5" data-source-line-end="7">World <strong>wide</strong></p>
    `;
    document.body.appendChild(root);
    const first = root.querySelectorAll("p")[0].firstChild!;
    const strong = root.querySelector("strong")!.firstChild!;
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    const range = document.createRange();
    range.setStart(first, 0);
    range.setEnd(strong, 4);
    sel.addRange(range);
    expect(lineRangeFromSourceLines(root, sel)).toEqual({ start: 3, end: 7 });
    sel.removeAllRanges();
    root.remove();
  });
});
