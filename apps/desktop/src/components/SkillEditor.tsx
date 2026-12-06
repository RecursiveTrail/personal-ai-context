import { useEffect, useState } from "react";
import type { Skill, SkillInput, SkillLink } from "../lib/tauriApi";
import { MarkdownViewer } from "./MarkdownViewer";

type Props = {
  /** `null` means a new, unsaved skill. */
  skill: Skill | null;
  links?: SkillLink[];
  busy: boolean;
  onSave: (input: SkillInput) => void;
  onDelete: (skill: Skill) => void;
  onLinkTo?: (skill: Skill) => void;
  onUnlink?: (skill: Skill, linkPath: string) => void;
};

const parseTags = (raw: string) =>
  raw
    .split(",")
    .map((t) => t.trim())
    .filter(Boolean);

/** Remount with a `key` when switching skills so the draft resets. */
export function SkillEditor({
  skill,
  links = [],
  busy,
  onSave,
  onDelete,
  onLinkTo,
  onUnlink,
}: Props) {
  const [title, setTitle] = useState(skill?.title ?? "");
  const [tags, setTags] = useState((skill?.tags ?? []).join(", "));
  const [body, setBody] = useState(skill?.body ?? "");
  const [mode, setMode] = useState<"edit" | "preview">("edit");
  const [confirmDelete, setConfirmDelete] = useState(false);

  const canSave = !busy && title.trim() !== "";

  useEffect(() => {
    if (!confirmDelete) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setConfirmDelete(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [confirmDelete]);

  return (
    <form
      className="editor"
      aria-label="Skill editor"
      onSubmit={(e) => {
        e.preventDefault();
        if (!canSave) return;
        onSave({
          id: skill?.id,
          title: title.trim(),
          body,
          tags: parseTags(tags),
        });
      }}
    >
      <label>
        Title
        <input value={title} onChange={(e) => setTitle(e.target.value)} />
      </label>
      <label>
        Tags (comma separated)
        <input value={tags} onChange={(e) => setTags(e.target.value)} />
      </label>
      <div className="skillModeToggle" role="tablist" aria-label="Skill body mode">
        <button
          type="button"
          role="tab"
          aria-selected={mode === "edit"}
          className={mode === "edit" ? "isActive" : undefined}
          onClick={() => setMode("edit")}
        >
          Edit
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={mode === "preview"}
          className={mode === "preview" ? "isActive" : undefined}
          onClick={() => setMode("preview")}
        >
          Preview
        </button>
      </div>
      {mode === "edit" ? (
        <label className="grow">
          Body
          <textarea value={body} onChange={(e) => setBody(e.target.value)} />
        </label>
      ) : (
        <div className="grow skillPreviewPane">
          <MarkdownViewer markdown={body || "_Nothing to preview._"} />
        </div>
      )}
      <div className="actions">
        <button type="submit" disabled={!canSave}>
          Save
        </button>
        {skill && onLinkTo ? (
          <button type="button" disabled={busy} onClick={() => onLinkTo(skill)}>
            Link to…
          </button>
        ) : null}
        {skill ? (
          <button
            type="button"
            className="danger"
            disabled={busy}
            onClick={() => setConfirmDelete(true)}
          >
            Delete
          </button>
        ) : null}
      </div>
      {skill && links.length > 0 ? (
        <div className="skillLinks">
          <h3>Linked copies</h3>
          <ul>
            {links.map((link) => (
              <li key={link.path}>
                <code className={link.ok ? undefined : "brokenLink"}>{link.path}</code>
                {onUnlink ? (
                  <button type="button" disabled={busy} onClick={() => onUnlink(skill, link.path)}>
                    Unlink
                  </button>
                ) : null}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      {skill && confirmDelete ? (
        <div className="modalBackdrop" onClick={() => setConfirmDelete(false)}>
          <div
            className="modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="delete-skill-title"
            onClick={(event) => event.stopPropagation()}
          >
            <h2 id="delete-skill-title">Delete skill</h2>
            <p className="modalCopy">
              Delete &ldquo;{skill.title}&rdquo;? This cannot be undone.
            </p>
            <div className="modalActions">
              <button type="button" onClick={() => setConfirmDelete(false)}>
                Cancel
              </button>
              <button
                type="button"
                className="danger"
                disabled={busy}
                onClick={() => {
                  setConfirmDelete(false);
                  onDelete(skill);
                }}
              >
                Confirm delete
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </form>
  );
}
