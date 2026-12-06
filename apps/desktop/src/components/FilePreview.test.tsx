import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const readWorkspaceFile = vi.fn();
vi.mock("../lib/tauriApi", () => ({
  readWorkspaceFile: (...args: unknown[]) => readWorkspaceFile(...args),
}));

import { FilePreview } from "./FilePreview";

beforeEach(() => {
  readWorkspaceFile.mockReset();
  readWorkspaceFile.mockResolvedValue({
    kind: "text",
    path: "a.ts",
    content: "one\ntwo\nthree\n",
  });
  Object.assign(navigator, {
    clipboard: { writeText: vi.fn().mockResolvedValue(undefined) },
  });
});

afterEach(() => {
  window.getSelection()?.removeAllRanges();
  cleanup();
});

async function selectLinesAndMouseUp(startLine: number, endLine: number) {
  await waitFor(() => expect(document.querySelector(".fileCodeView")).toBeTruthy());
  const root = document.querySelector(".fileCodeView") as HTMLElement;
  // jsdom Selection.addRange ignores ranges on detached nodes — ensure in document
  if (!document.body.contains(root)) {
    document.body.appendChild(root);
  }
  const texts = root.querySelectorAll(".fileCodeText");
  const tStart = texts[startLine - 1].firstChild!;
  const tEnd = texts[endLine - 1].firstChild!;
  const sel = window.getSelection()!;
  sel.removeAllRanges();
  const range = document.createRange();
  range.setStart(tStart, 0);
  range.setEnd(tEnd, (tEnd.textContent ?? "").length);
  sel.addRange(range);
  fireEvent.mouseUp(root);
  return root;
}

describe("FilePreview selection toolbar", () => {
  it("shows Add/Copy toolbar and copies or adds the line ref", async () => {
    const onAddToTerminal = vi.fn();
    render(
      <FilePreview
        relativePath="src/a.ts"
        onClose={() => {}}
        canAddToTerminal
        onAddToTerminal={onAddToTerminal}
      />,
    );

    await selectLinesAndMouseUp(1, 2);

    const toolbar = await screen.findByRole("toolbar", { name: "Selection actions" });
    expect(toolbar).toBeTruthy();
    const addBtn = screen.getByRole("button", { name: "Add to Terminal" });
    const copyBtn = screen.getByRole("button", { name: "Copy" });
    expect(addBtn).toBeTruthy();
    expect(copyBtn).toBeTruthy();
    expect((addBtn as HTMLButtonElement).disabled).toBe(false);

    fireEvent.click(copyBtn);
    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalledWith("src/a.ts:1-2");
    });

    fireEvent.click(addBtn);
    expect(onAddToTerminal).toHaveBeenCalledWith("src/a.ts:1-2");
  });

  it("disables Add to Terminal when canAddToTerminal is false", async () => {
    render(
      <FilePreview
        relativePath="src/a.ts"
        onClose={() => {}}
        canAddToTerminal={false}
        onAddToTerminal={vi.fn()}
      />,
    );

    await selectLinesAndMouseUp(1, 2);

    const addBtn = await screen.findByRole("button", { name: "Add to Terminal" });
    expect((addBtn as HTMLButtonElement).disabled).toBe(true);

    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalledWith("src/a.ts:1-2");
    });
  });

  it("offers Add/Copy for a markdown selection using approximate source lines", async () => {
    readWorkspaceFile.mockResolvedValue({
      kind: "text",
      path: "notes/a.md",
      content: "# Title\n\nHello world\n",
    });
    const onAddToTerminal = vi.fn();
    render(
      <FilePreview
        relativePath="notes/a.md"
        onClose={() => {}}
        canAddToTerminal
        onAddToTerminal={onAddToTerminal}
      />,
    );

    const paragraph = await waitFor(() => {
      const el = document.querySelector(".markdownViewer p");
      expect(el).toBeTruthy();
      return el as HTMLElement;
    });
    const start = paragraph.getAttribute("data-source-line");
    const end = paragraph.getAttribute("data-source-line-end");
    expect(start).toBe("3");
    expect(end).toBe("3");
    const text = paragraph.firstChild!;
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    const range = document.createRange();
    range.setStart(text, 0);
    range.setEnd(text, (text.textContent ?? "").length);
    sel.addRange(range);
    fireEvent.mouseUp(paragraph.closest(".markdownViewer")!);

    const expected =
      start === end ? `notes/a.md:${start}` : `notes/a.md:${start}-${end}`;
    expect(await screen.findByText(`≈ ${expected}`)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalledWith(expected);
    });
    fireEvent.click(screen.getByRole("button", { name: "Add to Terminal" }));
    expect(onAddToTerminal).toHaveBeenCalledWith(expected);
  });
});
