import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { UpdateBanner } from "./UpdateBanner";

afterEach(cleanup);

describe("UpdateBanner", () => {
  it("shows latest version and View / Dismiss actions", () => {
    const onView = vi.fn();
    const onDismiss = vi.fn();
    render(
      <UpdateBanner current="0.1.6" latest="0.1.7" onView={onView} onDismiss={onDismiss} />,
    );

    expect(screen.getByRole("status").textContent).toMatch(/0\.1\.7/);
    fireEvent.click(screen.getByRole("button", { name: "View" }));
    expect(onView).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });
});
