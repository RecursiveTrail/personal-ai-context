import { invoke } from "@tauri-apps/api/core";

export type Note = {
  id: string;
  title: string;
  shelf: string;
  tags: string[];
  created: string;
  updated: string;
  body: string;
  path: string;
};

export type NoteInput = {
  id?: string;
  title: string;
  shelf: string;
  body: string;
  tags?: string[];
};

export const listShelves = () => invoke<string[]>("list_shelves");

export const listNotes = (shelf?: string | null) =>
  invoke<Note[]>("list_notes", { shelf: shelf ?? null });

export const getNote = (idOrPath: string) => invoke<Note | null>("get_note", { idOrPath });

export const upsertNote = (input: NoteInput) => invoke<Note>("upsert_note", { input });

export const deleteNote = (idOrPath: string) => invoke<boolean>("delete_note", { idOrPath });

export type McpConnectInfo = {
  mcpBinary: string;
  packPath: string;
};

export const mcpConnectInfo = () => invoke<McpConnectInfo>("mcp_connect_info");


export type TerminalSessionInfo = { id: string; title: string };

export const terminalList = () => invoke<TerminalSessionInfo[]>("terminal_list");

export const terminalCreate = (cols: number, rows: number) =>
  invoke<TerminalSessionInfo>("terminal_create", { cols, rows });

export const terminalWrite = (id: string, data: string) =>
  invoke<void>("terminal_write", { id, data });

export const terminalResize = (id: string, cols: number, rows: number) =>
  invoke<void>("terminal_resize", { id, cols, rows });

export const terminalClose = (id: string) => invoke<void>("terminal_close", { id });

/** Inserts text into the session's input without pressing Enter. Unknown session ids are a no-op. */
export const terminalInsertText = (id: string, text: string) =>
  invoke<void>("terminal_insert_text", { id, text });

export type TerminalTheme = {
  preset: string;
  fontFamily: string;
  fontSize: number;
  foreground: string;
  background: string;
  cursor: string;
};

export type ViewPrefs = {
  showAppHeader: boolean;
  showTerminalHeader: boolean;
  showExplorerPanel: boolean;
};

export type TerminalPrefs = {
  workspaceCwd: string | null;
  theme: TerminalTheme;
  view: ViewPrefs;
};

export const getTerminalPrefs = () => invoke<TerminalPrefs>("get_terminal_prefs");

export const setTerminalPrefs = (prefs: TerminalPrefs) =>
  invoke<TerminalPrefs>("set_terminal_prefs", { prefs });

/** Resolves to the picked path, or null if the dialog was cancelled. */
export const pickWorkspaceFolder = () => invoke<string | null>("pick_workspace_folder");

export const clearWorkspaceFolder = () => invoke<TerminalPrefs>("clear_workspace_folder");

export type Skill = {
  id: string;
  title: string;
  tags: string[];
  created: string;
  updated: string;
  body: string;
  path: string;
};

export type SkillInput = {
  id?: string;
  title: string;
  body: string;
  tags?: string[];
};

export const listSkills = () => invoke<Skill[]>("list_skills");

export const getSkill = (idOrPath: string) => invoke<Skill | null>("get_skill", { idOrPath });

export const upsertSkill = (input: SkillInput) => invoke<Skill>("upsert_skill", { input });

export const deleteSkill = (idOrPath: string) => invoke<boolean>("delete_skill", { idOrPath });
