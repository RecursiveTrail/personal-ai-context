import { useCallback, useEffect, useState } from "react";
import { DeskEmptyState } from "./DeskEmptyState";
import { NoteEditor } from "./NoteEditor";
import { NoteList } from "./NoteList";
import { ShelfList } from "./ShelfList";
import * as api from "../lib/tauriApi";
import type { Note, NoteInput } from "../lib/tauriApi";

const NEW = "__new__";

export function Desk() {
  const [shelves, setShelves] = useState<string[]>([]);
  const [shelf, setShelf] = useState<string | null>(null);
  const [notes, setNotes] = useState<Note[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selected, setSelected] = useState<Note | null>(null);
  const [defaultShelf, setDefaultShelf] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      const [s, n] = await Promise.all([api.listShelves(), api.listNotes(shelf)]);
      setShelves(s);
      setNotes(n);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, [shelf]);

  useEffect(() => {
    void reload();
  }, [reload]);

  const select = async (id: string) => {
    setSelectedId(id);
    try {
      const loaded = await api.getNote(id);
      setSelected(loaded);
      setError(loaded ? null : `Note not found: ${id}`);
    } catch (e) {
      setError(String(e));
    }
  };

  const startNew = (shelfHint?: string) => {
    setSelectedId(NEW);
    setSelected(null);
    setDefaultShelf(shelfHint?.trim() || shelf || "");
  };

  const save = async (input: NoteInput) => {
    setBusy(true);
    try {
      const saved = await api.upsertNote(input);
      setSelectedId(saved.id);
      setSelected(saved);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (note: Note) => {
    setBusy(true);
    try {
      await api.deleteNote(note.id);
      setSelectedId(null);
      setSelected(null);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const editing = selectedId === NEW || selected !== null;

  return (
    <div className="desk">
      <ShelfList shelves={shelves} selected={shelf} onSelect={setShelf} />
      <NoteList
        notes={notes}
        selectedId={selectedId === NEW ? null : selectedId}
        onSelect={(id) => void select(id)}
        onNew={() => startNew()}
      />
      <main className="detail">
        {error ? (
          <p role="alert" className="error">
            {error}
          </p>
        ) : null}
        {editing ? (
          <NoteEditor
            key={`${selected?.id ?? NEW}:${defaultShelf}`}
            note={selected}
            shelves={shelves}
            defaultShelf={selectedId === NEW ? defaultShelf : (shelf ?? "")}
            busy={busy}
            onSave={(input) => void save(input)}
            onDelete={(note) => void remove(note)}
          />
        ) : (
          <DeskEmptyState onCreateNote={() => startNew()} onNewShelf={(name) => startNew(name)} />
        )}
      </main>
    </div>
  );
}
