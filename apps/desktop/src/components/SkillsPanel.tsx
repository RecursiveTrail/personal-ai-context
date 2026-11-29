import { useCallback, useEffect, useMemo, useState } from "react";
import { deleteSkill, getSkill, listSkills, upsertSkill, type Skill } from "../lib/tauriApi";

type SkillsPanelProps = {
  activeSessionId: string | null;
  /** Inserts text into the active terminal session's input. */
  onInsert: (text: string) => Promise<void>;
};

type Draft = { id?: string; title: string; tags: string; body: string };

const EMPTY_DRAFT: Draft = { title: "", tags: "", body: "" };

/** Skill slug = filename stem of `skills/<slug>.md`. */
export function skillSlug(skill: Skill): string {
  const file = skill.path.split("/").pop() ?? skill.path;
  return file.replace(/\.md$/i, "");
}

function parseTags(raw: string): string[] {
  return raw
    .split(",")
    .map((t) => t.trim())
    .filter(Boolean);
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function SkillsPanel({ activeSessionId, onInsert }: SkillsPanelProps) {
  const [skills, setSkills] = useState<Skill[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [query, setQuery] = useState("");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const list = await listSkills();
      setSkills(Array.isArray(list) ? list : []);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setLoaded(true);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return skills;
    return skills.filter(
      (s) =>
        s.title.toLowerCase().includes(q) ||
        skillSlug(s).toLowerCase().includes(q) ||
        s.tags.some((t) => t.toLowerCase().includes(q)),
    );
  }, [skills, query]);

  const insert = async (skill: Skill) => {
    if (!activeSessionId) {
      setError("No active terminal session. Open a terminal to insert a skill.");
      return;
    }
    try {
      await onInsert(`/skill ${skillSlug(skill)}\n`);
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const edit = async (skill: Skill) => {
    try {
      const full = (await getSkill(skill.id)) ?? skill;
      setDraft({ id: full.id, title: full.title, tags: full.tags.join(", "), body: full.body });
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const save = async () => {
    if (!draft) return;
    if (!draft.title.trim()) {
      setError("Title is required.");
      return;
    }
    try {
      await upsertSkill({
        ...(draft.id ? { id: draft.id } : {}),
        title: draft.title.trim(),
        body: draft.body,
        tags: parseTags(draft.tags),
      });
      setDraft(null);
      setError(null);
      await refresh();
    } catch (e) {
      setError(errorText(e));
    }
  };

  const remove = async (skill: Skill) => {
    try {
      await deleteSkill(skill.id);
      setConfirmDeleteId(null);
      if (draft?.id === skill.id) setDraft(null);
      setError(null);
      await refresh();
    } catch (e) {
      setError(errorText(e));
    }
  };

  if (draft) {
    return (
      <div className="skillsPanel">
        <label className="skillsField">
          Title
          <input
            type="text"
            value={draft.title}
            onChange={(e) => setDraft({ ...draft, title: e.target.value })}
          />
        </label>
        <label className="skillsField">
          Tags
          <input
            type="text"
            value={draft.tags}
            placeholder="comma, separated"
            onChange={(e) => setDraft({ ...draft, tags: e.target.value })}
          />
        </label>
        <label className="skillsField">
          Body
          <textarea
            rows={8}
            value={draft.body}
            onChange={(e) => setDraft({ ...draft, body: e.target.value })}
          />
        </label>
        {error && (
          <p className="skillsError" role="alert">
            {error}
          </p>
        )}
        <div className="skillsActions">
          <button type="button" onClick={() => void save()}>
            Save
          </button>
          <button
            type="button"
            onClick={() => {
              setDraft(null);
              setError(null);
            }}
          >
            Cancel
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="skillsPanel">
      <div className="skillsToolbar">
        <input
          type="search"
          aria-label="Filter skills"
          placeholder="Filter skills"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <button
          type="button"
          onClick={() => {
            setDraft(EMPTY_DRAFT);
            setError(null);
          }}
        >
          New skill
        </button>
      </div>
      {error && (
        <p className="skillsError" role="alert">
          {error}
        </p>
      )}
      {loaded && filtered.length === 0 && (
        <p className="explorerEmpty">{skills.length === 0 ? "No skills yet." : "No matching skills."}</p>
      )}
      <ul className="skillsList">
        {filtered.map((skill) => (
          <li key={skill.id} className="skillsItem">
            <button
              type="button"
              className="skillsInsert"
              title={`Insert /skill ${skillSlug(skill)}`}
              onClick={() => void insert(skill)}
            >
              {skill.title}
            </button>
            {confirmDeleteId === skill.id ? (
              <>
                <button
                  type="button"
                  className="skillsAction"
                  aria-label={`Confirm delete ${skill.title}`}
                  onClick={() => void remove(skill)}
                >
                  Confirm
                </button>
                <button type="button" className="skillsAction" onClick={() => setConfirmDeleteId(null)}>
                  Keep
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  className="skillsAction"
                  aria-label={`Edit ${skill.title}`}
                  onClick={() => void edit(skill)}
                >
                  Edit
                </button>
                <button
                  type="button"
                  className="skillsAction"
                  aria-label={`Delete ${skill.title}`}
                  onClick={() => setConfirmDeleteId(skill.id)}
                >
                  Delete
                </button>
              </>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
