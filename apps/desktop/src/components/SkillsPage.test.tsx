import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

import { SkillsPage } from "./SkillsPage";

let skills: {
  id: string;
  title: string;
  tags: string[];
  created: string;
  updated: string;
  body: string;
  path: string;
}[];

beforeEach(() => {
  skills = [
    {
      id: "skill_1",
      title: "Writing skills guideline",
      tags: ["writing"],
      created: "2026-01-01T00:00:00Z",
      updated: "2026-01-01T00:00:00Z",
      body: "# Hello\n\nWorld",
      path: "skills/writing-skills-guideline.md",
    },
  ];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: any) => {
    switch (cmd) {
      case "list_skills":
        return skills;
      case "get_skill":
        return skills.find((s) => s.id === args.idOrPath) ?? null;
      case "upsert_skill": {
        const input = args.input;
        if (input.id) {
          const i = skills.findIndex((s) => s.id === input.id);
          const updated = { ...skills[i], ...input, tags: input.tags ?? [] };
          skills = skills.map((s) => (s.id === input.id ? updated : s));
          return updated;
        }
        const created = {
          id: "skill_new",
          title: input.title,
          tags: input.tags ?? [],
          created: "2026-01-02T00:00:00Z",
          updated: "2026-01-02T00:00:00Z",
          body: input.body,
          path: `skills/${input.title.toLowerCase().replace(/\s+/g, "-")}.md`,
        };
        skills = [...skills, created];
        return created;
      }
      case "delete_skill":
        skills = skills.filter((s) => s.id !== args.idOrPath);
        return true;
      case "list_skill_links":
        return [];
      case "pick_link_folder":
        return null;
      case "link_skill":
        return { path: "/tmp/linked.md", ok: true };
      case "unlink_skill":
        return true;
      default:
        return undefined;
    }
  });
});

afterEach(cleanup);

describe("SkillsPage", () => {
  it("lists skills and shows markdown preview", async () => {
    render(<SkillsPage />);
    fireEvent.click(await screen.findByRole("button", { name: /Writing skills guideline/i }));
    await screen.findByDisplayValue("Writing skills guideline");
    fireEvent.click(screen.getByRole("tab", { name: "Preview" }));
    expect(await screen.findByRole("region", { name: "Markdown preview" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 1, name: "Hello" })).toBeTruthy();
  });

  it("creates a new skill", async () => {
    render(<SkillsPage />);
    fireEvent.click(await screen.findByRole("button", { name: "New skill" }));
    fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Ship checklist" } });
    fireEvent.change(screen.getByLabelText("Body"), { target: { value: "Run tests." } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("upsert_skill", {
        input: { id: undefined, title: "Ship checklist", body: "Run tests.", tags: [] },
      }),
    );
  });
});
