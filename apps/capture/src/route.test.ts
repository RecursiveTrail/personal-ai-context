import { describe, expect, it } from "vitest";
import { parseRoute, shelfHash } from "./route.js";

describe("parseRoute", () => {
  it("treats an empty hash as the landing page", () => {
    expect(parseRoute("")).toEqual({ view: "landing" });
    expect(parseRoute("#/")).toEqual({ view: "landing" });
    expect(parseRoute("#")).toEqual({ view: "landing" });
    expect(parseRoute("#install")).toEqual({ view: "landing" });
    expect(parseRoute("#shelves")).toEqual({ view: "landing" });
    expect(parseRoute("#skills")).toEqual({ view: "landing" });
    expect(parseRoute("#mcp")).toEqual({ view: "landing" });
  });

  it("reads the capture desk at #capture", () => {
    expect(parseRoute("#capture")).toEqual({ view: "hub" });
  });

  it("reads ledger and audio capture routes", () => {
    expect(parseRoute("#/ledger")).toEqual({ view: "ledger" });
    expect(parseRoute("#/audio")).toEqual({ view: "audio" });
  });

  it("reads the install guide route", () => {
    expect(parseRoute("#/install")).toEqual({ view: "install" });
  });

  it("reads the how-to route", () => {
    expect(parseRoute("#/guide")).toEqual({ view: "guide" });
  });

  it("reads a shelf slug", () => {
    expect(parseRoute("#/shelf/preferences")).toEqual({
      view: "shelf",
      slug: "preferences",
    });
    expect(parseRoute(shelfHash("reading notes"))).toEqual({
      view: "shelf",
      slug: "reading notes",
    });
  });
});
