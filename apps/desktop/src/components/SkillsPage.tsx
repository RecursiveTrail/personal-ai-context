import { useCallback, useEffect, useState } from "react";
import { SkillEditor } from "./SkillEditor";
import { SkillList } from "./SkillList";
import * as api from "../lib/tauriApi";
import type { Skill, SkillInput } from "../lib/tauriApi";

const NEW = "__new__";

export function SkillsPage() {
  const [skills, setSkills] = useState<Skill[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selected, setSelected] = useState<Skill | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      setSkills(await api.listSkills());
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const select = async (id: string) => {
    setSelectedId(id);
    try {
      const loaded = await api.getSkill(id);
      setSelected(loaded);
      setError(loaded ? null : `Skill not found: ${id}`);
    } catch (e) {
      setError(String(e));
    }
  };

  const save = async (input: SkillInput) => {
    setBusy(true);
    try {
      const saved = await api.upsertSkill(input);
      setSelectedId(saved.id);
      setSelected(saved);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (skill: Skill) => {
    setBusy(true);
    try {
      await api.deleteSkill(skill.id);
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
    <div className="desk skillsDesk">
      <SkillList
        skills={skills}
        selectedId={selectedId === NEW ? null : selectedId}
        onSelect={(id) => void select(id)}
        onNew={() => {
          setSelectedId(NEW);
          setSelected(null);
        }}
      />
      <main className="detail">
        {error ? (
          <p role="alert" className="error">
            {error}
          </p>
        ) : null}
        {editing ? (
          <SkillEditor
            key={selected?.id ?? NEW}
            skill={selected}
            busy={busy}
            onSave={(input) => void save(input)}
            onDelete={(skill) => void remove(skill)}
          />
        ) : (
          <p className="muted">Select a skill or create a new one.</p>
        )}
      </main>
    </div>
  );
}
