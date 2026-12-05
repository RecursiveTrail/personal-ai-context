import type { Skill } from "../lib/tauriApi";

type Props = {
  skills: Skill[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onNew: () => void;
};

export function SkillList({ skills, selectedId, onSelect, onNew }: Props) {
  return (
    <section className="notes" aria-label="Skills">
      <header>
        <h2>Skills</h2>
        <button type="button" onClick={onNew}>
          New skill
        </button>
      </header>
      {skills.length === 0 ? (
        <p className="muted">No skills yet.</p>
      ) : (
        <ul>
          {skills.map((skill) => (
            <li key={skill.id}>
              <button
                type="button"
                aria-pressed={selectedId === skill.id}
                onClick={() => onSelect(skill.id)}
              >
                <span className="note-title">{skill.title || "Untitled"}</span>
                <span className="note-meta">{skill.path}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
