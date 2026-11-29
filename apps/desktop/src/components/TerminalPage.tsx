import { useCallback, useEffect, useRef, useState } from "react";
import { listenTerminalExit, listenTerminalPrefs, listenTerminalViewPrefs } from "../lib/terminalEvents";
import { FilesPanelPlaceholder } from "./FilesPanelPlaceholder";
import { SkillsPanel } from "./SkillsPanel";
import { XtermPane } from "./XtermPane";
import { TerminalThemePanel } from "./TerminalThemePanel";
import { DEFAULT_THEME } from "../lib/terminalTheme";
import {
  clearWorkspaceFolder,
  getTerminalPrefs,
  setTerminalPrefs,
  terminalClose,
  terminalCreate,
  terminalInsertText,
  terminalList,
  type TerminalPrefs,
  type TerminalTheme,
  type ViewPrefs,
  type TerminalSessionInfo,
} from "../lib/tauriApi";

const DEFAULT_VIEW: ViewPrefs = {
  showAppHeader: true,
  showTerminalHeader: true,
  showExplorerPanel: true,
};

type ExplorerTab = "skills" | "files";

type Status = { kind: "info" | "error"; text: string } | null;

type TerminalPageProps = {
  /** True while the Terminal route is shown. Sessions are first created on the first visit. */
  visible: boolean;
};

export function TerminalPage({ visible }: TerminalPageProps) {
  const [tabs, setTabs] = useState<TerminalSessionInfo[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [status, setStatus] = useState<Status>(null);
  const [ready, setReady] = useState(false);
  const [prefs, setPrefs] = useState<TerminalPrefs | null>(null);
  const [themeOpen, setThemeOpen] = useState(false);
  const [explorerTab, setExplorerTab] = useState<ExplorerTab>("skills");
  const tabIds = useRef<Set<string>>(new Set());
  const tabsRef = useRef<TerminalSessionInfo[]>([]);
  const initStarted = useRef(false);
  const prefsRef = useRef<TerminalPrefs | null>(null);
  prefsRef.current = prefs;
  const saveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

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
      .then(setPrefs)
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
    void listenTerminalPrefs(setPrefs).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // View-menu toggles pushed from the backend.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listenTerminalViewPrefs((view) =>
      setPrefs((current) => (current ? { ...current, view } : current)),
    ).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const clearWorkspace = async () => {
    try {
      // Use the returned prefs: the backend may not emit an event on clear.
      setPrefs(await clearWorkspaceFolder());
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

  const view = prefs?.view ?? DEFAULT_VIEW;

  return (
    <section className="terminalPage" aria-label="Terminal">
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
      {view.showTerminalHeader && (
        <div className="terminalStrip">
          <span className="terminalCwd" data-testid="terminal-cwd" title={prefs?.workspaceCwd ?? undefined}>
            {prefs?.workspaceCwd ?? "Home"}
          </span>
          {prefs?.workspaceCwd && (
            <button type="button" className="terminalStripBtn" onClick={() => void clearWorkspace()}>
              Clear workspace
            </button>
          )}
          <button
            type="button"
            className="terminalStripBtn"
            aria-expanded={themeOpen}
            onClick={() => setThemeOpen((o) => !o)}
          >
            Theme
          </button>
        </div>
      )}
      {view.showTerminalHeader && themeOpen && prefs && (
        <TerminalThemePanel theme={prefs.theme} onChange={changeTheme} />
      )}
      {status && (
        <p
          className={status.kind === "error" ? "terminalStatus error" : "terminalStatus"}
          role={status.kind === "error" ? "alert" : "status"}
        >
          {status.text}
        </p>
      )}
      <div className="terminalBody">
        {view.showExplorerPanel && (
          <aside className="explorer" aria-label="Explorer">
            <div className="explorerTabs">
              <button
                type="button"
                className={explorerTab === "skills" ? "explorerTab isActive" : "explorerTab"}
                aria-pressed={explorerTab === "skills"}
                onClick={() => setExplorerTab("skills")}
              >
                Skills
              </button>
              <button
                type="button"
                className={explorerTab === "files" ? "explorerTab isActive" : "explorerTab"}
                aria-pressed={explorerTab === "files"}
                onClick={() => setExplorerTab("files")}
              >
                Files
              </button>
            </div>
            <div className="explorerBody">
              {explorerTab === "skills" ? (
                <SkillsPanel
                  activeSessionId={activeId}
                  onInsert={(text) => (activeId ? terminalInsertText(activeId, text) : Promise.resolve())}
                />
              ) : (
                <FilesPanelPlaceholder />
              )}
            </div>
          </aside>
        )}
        <div className="terminalMain">
          {activeId ? (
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
  );
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
