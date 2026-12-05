import { useEffect, useState } from "react";
import type { Note, NoteInput } from "../lib/tauriApi";

type Props = {
  /** `null` means a new, unsaved note. */
  note: Note | null;
  shelves: string[];
  defaultShelf: string;
  busy: boolean;
  onSave: (input: NoteInput) => void;
  onDelete: (note: Note) => void;
};

const parseTags = (raw: string) =>
  raw
    .split(",")
    .map((t) => t.trim())
    .filter(Boolean);

/** Remount with a `key` when switching notes so the draft resets. */
export function NoteEditor({ note, shelves, defaultShelf, busy, onSave, onDelete }: Props) {
  const [title, setTitle] = useState(note?.title ?? "");
  const [shelf, setShelf] = useState(note?.shelf ?? defaultShelf);
  const [tags, setTags] = useState((note?.tags ?? []).join(", "));
  const [body, setBody] = useState(note?.body ?? "");
  const [confirmDelete, setConfirmDelete] = useState(false);

  const canSave = !busy && title.trim() !== "" && shelf.trim() !== "";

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
      aria-label="Note editor"
      onSubmit={(e) => {
        e.preventDefault();
        if (!canSave) return;
        onSave({
          id: note?.id,
          title: title.trim(),
          shelf: shelf.trim(),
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
        Shelf
        <input list="shelf-options" value={shelf} onChange={(e) => setShelf(e.target.value)} />
        <datalist id="shelf-options">
          {shelves.map((s) => (
            <option key={s} value={s} />
          ))}
        </datalist>
      </label>
      <label>
        Tags (comma separated)
        <input value={tags} onChange={(e) => setTags(e.target.value)} />
      </label>
      <label className="grow">
        Body
        <textarea value={body} onChange={(e) => setBody(e.target.value)} />
      </label>
      <div className="actions">
        <button type="submit" disabled={!canSave}>
          Save
        </button>
        {note ? (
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
      {note && confirmDelete ? (
        <div
          className="modalBackdrop"
          onClick={() => setConfirmDelete(false)}
        >
          <div
            className="modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="delete-note-title"
            onClick={(event) => event.stopPropagation()}
          >
            <h2 id="delete-note-title">Delete note</h2>
            <p className="modalCopy">
              Delete &ldquo;{note.title}&rdquo;? This cannot be undone.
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
                  onDelete(note);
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
