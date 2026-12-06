import { useCallback, useEffect, useState } from "react";
import { SkillEditor } from "./SkillEditor";
import { SkillList } from "./SkillList";
import * as api from "../lib/tauriApi";
import type { Skill, SkillInput, SkillLink } from "../lib/tauriApi";

const NEW = "__new__";

export function SkillsPage() {
  const [skills, setSkills] = useState<Skill[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selected, setSelected] = useState<Skill | null>(null);
  const [links, setLinks] = useState<SkillLink[]>([]);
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

  const loadLinks = async (id: string) => {
    try {
      setLinks(await api.listSkillLinks(id));
    } catch {
      setLinks([]);
    }
  };

  const select = async (id: string) => {
    setSelectedId(id);
    try {
      const loaded = await api.getSkill(id);
      setSelected(loaded);
      setError(loaded ? null : `Skill not found: ${id}`);
      if (loaded) await loadLinks(loaded.id);
      else setLinks([]);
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
      await loadLinks(saved.id);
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
      setLinks([]);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const linkTo = async (skill: Skill) => {
    setBusy(true);
    try {
      const dir = await api.pickLinkFolder();
      if (!dir) return;
      await api.linkSkill(skill.id, dir);
      await loadLinks(skill.id);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const unlink = async (skill: Skill, linkPath: string) => {
    setBusy(true);
    try {
      await api.unlinkSkill(skill.id, linkPath);
      await loadLinks(skill.id);
      setError(null);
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
          setLinks([]);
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
            links={links}
            busy={busy}
            onSave={(input) => void save(input)}
            onDelete={(skill) => void remove(skill)}
            onLinkTo={(skill) => void linkTo(skill)}
            onUnlink={(skill, path) => void unlink(skill, path)}
          />
        ) : (
          <p className="muted">Select a skill or create a new one.</p>
        )}
      </main>
    </div>
  );
}
