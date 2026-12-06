import { describe, expect, it } from "vitest";
import { osc52Reply, parseOsc52 } from "./osc52";

describe("parseOsc52", () => {
  it("reads a clipboard query", () => {
    expect(parseOsc52("c;?")).toEqual({ op: "read" });
  });

  it("decodes a clipboard write", () => {
    expect(parseOsc52("c;aGVsbG8=")).toEqual({ op: "write", text: "hello" });
  });

  it("rejects a payload without a selection separator", () => {
    expect(parseOsc52("nope")).toBeNull();
  });
});

describe("osc52Reply", () => {
  it("wraps text as an OSC 52 reply", () => {
    expect(osc52Reply("hello")).toBe("\x1b]52;c;aGVsbG8=\x1b\\");
  });
});
