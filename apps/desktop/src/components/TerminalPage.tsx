import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { listenTerminalExit, listenTerminalPrefs } from "../lib/terminalEvents";
import { FilePreview } from "./FilePreview";
import { FileTree } from "./FileTree";
import { XtermPane } from "./XtermPane";
import { TerminalThemePanel } from "./TerminalThemePanel";
import { DEFAULT_THEME } from "../lib/terminalTheme";
import {
  clearWorkspaceFolder,
  getTerminalPrefs,
  setTerminalPrefs,
  terminalCd,
  terminalClose,
  terminalCreate,
  terminalList,
  type TerminalPrefs,
  type TerminalTheme,
  type TerminalSessionInfo,
} from "../lib/tauriApi";

type Status = { kind: "info" | "error"; text: string } | null;

type TerminalPageProps = {
  /** True while the Terminal route is shown. Sessions are first created on the first visit. */
  visible: boolean;
  /** When set, workspace label + tabs render into the app topbar instead of the page. */
  headerSlot?: HTMLElement | null;
};

export function TerminalPage({ visible, headerSlot = null }: TerminalPageProps) {
  const [tabs, setTabs] = useState<TerminalSessionInfo[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [status, setStatus] = useState<Status>(null);
  const [ready, setReady] = useState(false);
  const [prefs, setPrefs] = useState<TerminalPrefs | null>(null);
  const [themeOpen, setThemeOpen] = useState(false);
  const [previewPath, setPreviewPath] = useState<string | null>(null);
  const tabIds = useRef<Set<string>>(new Set());
  const tabsRef = useRef<TerminalSessionInfo[]>([]);
  const initStarted = useRef(false);
  const prefsRef = useRef<TerminalPrefs | null>(null);
  prefsRef.current = prefs;
  const activeIdRef = useRef<string | null>(null);
  activeIdRef.current = activeId;
  const saveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  /** Apply prefs and `cd` the active tab when workspace folder changes. */
  const applyPrefs = useCallback((next: TerminalPrefs) => {
    const prev = prefsRef.current;
    prefsRef.current = next;
    setPrefs(next);
    if (prev && prev.workspaceCwd !== next.workspaceCwd) {
      setPreviewPath(null);
      const id = activeIdRef.current;
      if (id) {
        void terminalCd(id, next.workspaceCwd).catch((e) =>
          setStatus({ kind: "error", text: errorText(e) }),
        );
      }
    }
  }, []);

  const toggleFileTree = () => {
    const base = prefsRef.current;
    if (!base) return;
    const next = { ...base, fileTreeOpen: !(base.fileTreeOpen ?? true) };
    prefsRef.current = next;
    setPrefs(next);
    void setTerminalPrefs(next).catch((e) => setStatus({ kind: "error", text: errorText(e) }));
  };

  const flushSave = useCallback(() => {
    saveTimer.current = null;
    const latest = prefsRef.current;
    if (!latest) return;
    setTerminalPrefs(latest).catch((e) => setStatus({ kind: "error", text: errorText(e) }));
  }, []);

  // Apply theme edits instantly; persist after 300ms of quiet.
  const changeTheme = (theme: TerminalTheme) => {
    const base = prefsRef.current;
    if (!base) return;
    const next = { ...base, theme };
    prefsRef.current = next;
    setPrefs(next);
    if (saveTimer.current) clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(flushSave, 300);
  };

  // Persist any pending edit on unmount.
  useEffect(
    () => () => {
      if (saveTimer.current) {
        clearTimeout(saveTimer.current);
        flushSave();
      }
    },
    [flushSave],
  );

  const addTab = useCallback((session: TerminalSessionInfo) => {
    tabIds.current.add(session.id);
    if (!tabsRef.current.some((t) => t.id === session.id)) {
      tabsRef.current = [...tabsRef.current, session];
      setTabs(tabsRef.current);
    }
    setActiveId(session.id);
  }, []);

  const removeTab = useCallback((id: string) => {
    tabIds.current.delete(id);
    const prev = tabsRef.current;
    const index = prev.findIndex((t) => t.id === id);
    if (index === -1) return;
    const next = prev.filter((t) => t.id !== id);
    tabsRef.current = next;
    setTabs(next);
    setActiveId((current) =>
      current === id ? (next[Math.min(index, next.length - 1)]?.id ?? null) : current,
    );
  }, []);

  const create = useCallback(async () => {
    try {
      const session = await terminalCreate(80, 24);
      addTab(session);
      setStatus(null);
    } catch (e) {
      setStatus({ kind: "error", text: errorText(e) });
    }
  }, [addTab]);

  // Restore existing sessions (or auto-create one) exactly once, on the first
  // time the page becomes visible, even under StrictMode.
  useEffect(() => {
    if (!visible || initStarted.current) return;
    initStarted.current = true;
    void getTerminalPrefs()
      .then((p) => {
        prefsRef.current = p;
        setPrefs(p);
      })
      .catch((e) => setStatus({ kind: "error", text: errorText(e) }));
    void (async () => {
      try {
        const existing = await terminalList();
        if (existing.length > 0) {
          existing.forEach((s) => tabIds.current.add(s.id));
          tabsRef.current = existing;
          setTabs(existing);
          setActiveId(existing[0].id);
        } else {
          await create();
        }
      } catch (e) {
        setStatus({ kind: "error", text: errorText(e) });
      } finally {
        setReady(true);
      }
    })();
  }, [visible, create]);

  // Exit events may arrive after an explicit close; ignore unknown ids.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listenTerminalExit(({ id }) => {
      if (!tabIds.current.has(id)) return;
      removeTab(id);
      setStatus({ kind: "info", text: "Session exited" });
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [removeTab]);

  // Prefs changes pushed from the backend (e.g. File → Open Folder…).
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listenTerminalPrefs(applyPrefs).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [applyPrefs]);

  const clearWorkspace = async () => {
    try {
      // Apply returned prefs so tests (and UI) update even if the emit is missed.
      applyPrefs(await clearWorkspaceFolder());
    } catch (e) {
      setStatus({ kind: "error", text: errorText(e) });
    }
  };

  const close = async (id: string) => {
    removeTab(id);
    try {
      await terminalClose(id);
    } catch (e) {
      setStatus({ kind: "error", text: errorText(e) });
    }
  };

  const workspaceLabel = folderDisplayName(prefs?.workspaceCwd ?? null);

  const headerChrome = (
    <div className="terminalHeaderChrome">
      <div className="terminalWorkspaceLabel">
        <span
          className="terminalCwd"
          data-testid="terminal-cwd"
          title={prefs?.workspaceCwd ?? "Home"}
        >
          {workspaceLabel}
        </span>
        {prefs?.workspaceCwd ? (
          <button type="button" className="terminalStripBtn" onClick={() => void clearWorkspace()}>
            Clear
          </button>
        ) : null}
      </div>
      <div className="terminalTabs" role="tablist" aria-label="Terminal sessions">
        {tabs.map((tab) => (
          <div key={tab.id} className={tab.id === activeId ? "terminalTab isActive" : "terminalTab"}>
            <button
              type="button"
              role="tab"
              aria-selected={tab.id === activeId}
              className="terminalTabSelect"
              onClick={() => setActiveId(tab.id)}
            >
              {tab.title}
            </button>
            <button
              type="button"
              className="terminalTabClose"
              aria-label={`Close ${tab.title}`}
              onClick={() => void close(tab.id)}
            >
              ×
            </button>
          </div>
        ))}
        {tabs.length > 0 && (
          <button
            type="button"
            className="terminalTabNew"
            aria-label="New terminal"
            onClick={() => void create()}
          >
            +
          </button>
        )}
      </div>
    </div>
  );

  const useAppHeader = Boolean(headerSlot);
  let headerPortal: ReactNode = null;
  if (useAppHeader && visible && headerSlot) {
    headerPortal = createPortal(headerChrome, headerSlot);
  }

  return (
    <>
      {headerPortal}
      <section className="terminalPage" aria-label="Terminal">
        {!useAppHeader ? headerChrome : null}
        <div className="terminalStrip">
          <button
            type="button"
            className="terminalStripBtn"
            aria-expanded={themeOpen}
            onClick={() => setThemeOpen((o) => !o)}
          >
            Theme
          </button>
        </div>
        {themeOpen && prefs && <TerminalThemePanel theme={prefs.theme} onChange={changeTheme} />}
        <p
          className={status?.kind === "error" ? "terminalStatus error" : "terminalStatus"}
          role={status?.kind === "error" ? "alert" : "status"}
        >
          {status?.text ?? ""}
        </p>
        <div className="terminalWorkspace">
          <FileTree
            workspaceCwd={prefs?.workspaceCwd ?? null}
            open={prefs?.fileTreeOpen ?? true}
            onToggleOpen={toggleFileTree}
            selectedPath={previewPath}
            onSelectFile={setPreviewPath}
          />
          {previewPath ? (
            <FilePreview relativePath={previewPath} onClose={() => setPreviewPath(null)} />
          ) : null}
          <div className="terminalMainColumn">
            {activeId ? (
              <div className="terminalBody">
                <div className="terminalPanes">
                  {tabs.map((t) => (
                    <XtermPane
                      key={t.id}
                      sessionId={t.id}
                      active={t.id === activeId}
                      theme={prefs?.theme ?? DEFAULT_THEME}
                    />
                  ))}
                </div>
              </div>
            ) : (
              ready && (
                <div className="terminalEmpty">
                  <p>No sessions</p>
                  <button type="button" onClick={() => void create()}>
                    New terminal
                  </button>
                </div>
              )
            )}
          </div>
        </div>
      </section>
    </>
  );
}

/** Basename of a workspace path, or `Home` when unset. */
export function folderDisplayName(cwd: string | null): string {
  if (!cwd) return "Home";
  const parts = cwd.replace(/\\/g, "/").split("/").filter(Boolean);
  return parts[parts.length - 1] || cwd;
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
