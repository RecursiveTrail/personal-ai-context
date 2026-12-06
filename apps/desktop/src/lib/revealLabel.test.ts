import { describe, expect, it } from "vitest";
import { revealLabel } from "./revealLabel";

describe("revealLabel", () => {
  it("returns platform-specific copy", () => {
    expect(revealLabel("macos")).toBe("Reveal in Finder");
    expect(revealLabel("windows")).toBe("Reveal in File Explorer");
    expect(revealLabel("linux")).toBe("Open Containing Folder");
  });
});
