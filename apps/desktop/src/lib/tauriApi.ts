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

export type SkillLink = {
  path: string;
  ok: boolean;
};

export const linkSkill = (skillId: string, targetDir: string) =>
  invoke<SkillLink>("link_skill", { skillId, targetDir });

export const unlinkSkill = (skillId: string, linkPath: string) =>
  invoke<boolean>("unlink_skill", { skillId, linkPath });

export const listSkillLinks = (skillId: string) =>
  invoke<SkillLink[]>("list_skill_links", { skillId });

export const openPackFolder = () => invoke<void>("open_pack_folder");

export const pickPackFolder = () => invoke<Status | null>("pick_pack_folder");

export const pickLinkFolder = () => invoke<string | null>("pick_link_folder");

export type Status = {
  packPath: string;
  notes: number;
  httpAddr: string;
};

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

/** Change cwd of an existing session. Pass `null` for home (`~`). */
export const terminalCd = (id: string, path: string | null) =>
  invoke<void>("terminal_cd", { id, path });

export const terminalResize = (id: string, cols: number, rows: number) =>
  invoke<void>("terminal_resize", { id, cols, rows });

export const terminalClose = (id: string) => invoke<void>("terminal_close", { id });

export type TerminalSurfaceBounds = {
  visible: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  /** `window.innerHeight` — pairs with native webview height for windowed inset. */
  viewportHeight?: number;
  sessionId: string;
  /** Working directory for Ghostty-owned shells. */
  cwd?: string;
  fontFamily: string;
  fontSize: number;
  foreground: string;
  background: string;
  cursor: string;
  /** 16 ANSI colors (normal + bright), same as xterm theme. */
  ansi?: string[];
  clipboardAccess: string;
};

/** Returns true when the native grid owns the pane on this platform. */
export const setTerminalSurface = (bounds: TerminalSurfaceBounds) =>
  invoke<boolean>("terminal_surface_set_bounds", { bounds });

export const terminalSurfacePaste = (id: string) =>
  invoke<void>("terminal_surface_paste", { id });

/** macOS: show native Terminal workbench and hide WKWebView. Returns false on other platforms. */
export const setTerminalRouteActive = (active: boolean, chromeObscured = false) =>
  invoke<boolean>("terminal_route_set_active", { active, chromeObscured });

export type TerminalTheme = {
  preset: string;
  fontFamily: string;
  fontSize: number;
  foreground: string;
  background: string;
  cursor: string;
};

/** How the terminal may use the clipboard. */
export type ClipboardAccess = "ask" | "allow" | "deny";

export function clipboardAccessOf(value: string | undefined): ClipboardAccess {
  if (value === "allow" || value === "deny") return value;
  return "ask";
}

export type TerminalPrefs = {
  workspaceCwd: string | null;
  theme: TerminalTheme;
  fileTreeOpen?: boolean;
  workbenchThemeId?: string;
  editorThemeId?: string;
  clipboardAccess?: ClipboardAccess;
};

export type WorkspaceDirEntry = {
  name: string;
  path: string;
  kind: "file" | "dir";
};

export type WorkspaceFileContent =
  | { kind: "text"; path: string; content: string }
  | { kind: "binary"; path: string; message: string }
  | { kind: "tooLarge"; path: string; message: string };

export const listWorkspaceDir = (relativePath = "") =>
  invoke<WorkspaceDirEntry[]>("list_workspace_dir", { relativePath });

export const readWorkspaceFile = (relativePath: string) =>
  invoke<WorkspaceFileContent>("read_workspace_file", { relativePath });

export const resolveWorkspacePath = (relativePath: string) =>
  invoke<string>("resolve_workspace_path", { relativePath });

export const revealWorkspacePath = (relativePath: string) =>
  invoke<void>("reveal_workspace_path", { relativePath });

/** OS clipboard read. Does not show the macOS webview Paste button. */
export const readClipboardText = () => invoke<string>("read_clipboard_text");

/** OS clipboard write. Works after an await, unlike webview `writeText`. */
export const writeClipboardText = (text: string) =>
  invoke<void>("write_clipboard_text", { text });

export const getTerminalPrefs = () => invoke<TerminalPrefs>("get_terminal_prefs");

export const setTerminalPrefs = (prefs: TerminalPrefs) =>
  invoke<TerminalPrefs>("set_terminal_prefs", { prefs });

/** Resolves to the picked path, or null if the dialog was cancelled. */
export const pickWorkspaceFolder = () => invoke<string | null>("pick_workspace_folder");

export const clearWorkspaceFolder = () => invoke<TerminalPrefs>("clear_workspace_folder");

export type RestartTerminal = {
  title: string;
  cwd: string | null;
};

export type RestartState = {
  version: number;
  route: string;
  terminals: RestartTerminal[];
  activeIndex: number;
  savedAt: string;
};

export type UpdateCheckResult =
  | { status: "upToDate"; current: string; latest: string }
  | {
      status: "available";
      current: string;
      latest: string;
      notes: string | null;
      assetName: string;
      assetUrl: string;
      assetDigest: string | null;
    }
  | { status: "unsupported"; current: string; latest: string; releaseUrl: string }
  | { status: "error"; message: string };

export type DownloadUpdateResult = { path: string };

export type DownloadProgress = {
  received: number;
  total: number | null;
};

/** Native Update screen on Terminal workbench; React dialog otherwise. */
export const openUpdateUi = () => invoke<void>("open_update_ui");

export const checkForUpdates = () => invoke<UpdateCheckResult>("check_for_updates");

export const downloadUpdate = (assetUrl: string, assetDigest: string | null) =>
  invoke<DownloadUpdateResult>("download_update", { assetUrl, assetDigest });

export const cancelDownload = () => invoke<void>("cancel_download");

export const installAndRestart = (dmgPath: string, restart: RestartState) =>
  invoke<void>("install_and_restart", { dmgPath, restart });

export const openReleasePage = (url: string) => invoke<void>("open_release_page", { url });

export const takeRestartState = () => invoke<RestartState | null>("take_restart_state");

export const saveRestartState = (state: RestartState) =>
  invoke<void>("save_restart_state", { state });
