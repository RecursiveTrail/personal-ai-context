import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { PaneSplitter } from "./PaneSplitter";

describe("PaneSplitter", () => {
  it("reports horizontal drag deltas", () => {
    const onDrag = vi.fn();
    const { getByRole } = render(
      <PaneSplitter aria-label="Resize tree" onDrag={onDrag} />,
    );
    const handle = getByRole("separator", { name: "Resize tree" });
    fireEvent.pointerDown(handle, { clientX: 100, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 140, pointerId: 1 });
    expect(onDrag).toHaveBeenCalledWith(40);
    fireEvent.pointerUp(window, { pointerId: 1 });
  });
});
