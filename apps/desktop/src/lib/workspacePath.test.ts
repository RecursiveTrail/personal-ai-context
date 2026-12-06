import { describe, expect, it } from "vitest";
import { joinAbsolutePath } from "./workspacePath";

describe("joinAbsolutePath", () => {
  it("joins a workspace root and a relative path", () => {
    expect(joinAbsolutePath("/tmp/ws", "src/a.ts")).toBe("/tmp/ws/src/a.ts");
    expect(joinAbsolutePath("/tmp/ws/", "src/a.ts")).toBe("/tmp/ws/src/a.ts");
  });

  it("returns the root when the relative path is empty", () => {
    expect(joinAbsolutePath("/tmp/ws/", "")).toBe("/tmp/ws");
  });

  it("uses backslashes for a Windows root", () => {
    expect(joinAbsolutePath("C:\\ws", "src/a.ts")).toBe("C:\\ws\\src\\a.ts");
  });
});
