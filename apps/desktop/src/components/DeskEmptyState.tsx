const SUGGESTED_SHELVES = [
  "preferences",
  "routines",
  "ai-collaboration",
  "goals",
  "work",
  "personal",
] as const;

type Props = {
  onCreateNote: () => void;
  onNewShelf: (shelf: string) => void;
};

export function DeskEmptyState({ onCreateNote, onNewShelf }: Props) {
  return (
    <div className="deskEmpty" aria-label="About shelves">
      <h2>Shelves</h2>
      <p>
        Shelves are top-level folders that group your notes (for example{" "}
        <code>preferences</code> or <code>work</code>). Agents search and write context by shelf
        name.
      </p>
      <p>
        A shelf appears in the sidebar when it has at least one note. Saving a note into a new shelf
        name creates that folder automatically.
      </p>
      <div className="deskEmptyActions">
        <button type="button" onClick={onCreateNote}>
          Create note
        </button>
        <button
          type="button"
          onClick={() => {
            const name = window.prompt("New shelf name");
            const trimmed = name?.trim();
            if (trimmed) onNewShelf(trimmed);
          }}
        >
          New shelf
        </button>
      </div>
      <p className="muted">Or start from a suggested shelf:</p>
      <div className="shelfChips">
        {SUGGESTED_SHELVES.map((shelf) => (
          <button key={shelf} type="button" className="shelfChip" onClick={() => onNewShelf(shelf)}>
            {shelf}
          </button>
        ))}
      </div>
    </div>
  );
}
