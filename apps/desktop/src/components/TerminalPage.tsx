import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import {
  listenOpenPreferences,
  listenTerminalClipboardAsk,
  listenTerminalExit,
  listenTerminalPrefs,
} from "../lib/terminalEvents";
import { FilePreview } from "./FilePreview";
import { FileTree } from "./FileTree";
import { PaneSplitter } from "./PaneSplitter";
import { ThemePreferences } from "./ThemePreferences";

/** Web xterm is a fallback only (non-macOS / native probe miss) — keep it out of the macOS path. */
const XtermPane = lazy(async () => {
  const mod = await import("./XtermPane");
  return { default: mod.XtermPane };
});
import { chromeCssVars, chromeTokens } from "../lib/terminalChrome";
import { ansiPaletteHex, DEFAULT_THEME } from "../lib/terminalTheme";
import {
  DEFAULT_THEME_PRESET_ID,
  editorCssVars,
  getThemePreset,
  workbenchCssVars,
} from "../lib/themePresets";
import {
  clipboardAccessOf,
  getTerminalPrefs,
  setTerminalPrefs,
  setTerminalSurface,
  terminalCd,
  terminalClose,
  terminalCreate,
  terminalList,
  terminalSurfacePaste,
  terminalWrite,
  type RestartTerminal,
  type TerminalPrefs,
  type TerminalTheme,
  type TerminalSessionInfo,
} from "../lib/tauriApi";

const MIN_TREE = 140;
const MIN_PREVIEW = 200;
const MIN_TERMINAL = 200;
const DEFAULT_TREE_WIDTH = 220;
const DEFAULT_PREVIEW_WIDTH = 360;

type Status = { kind: "info" | "error"; text: string } | null;

type TabInfo = TerminalSessionInfo & { cwd: string | null };

export type RestartSnapshot = {
  terminals: RestartTerminal[];
  activeIndex: number;
};

type TerminalPageProps = {
  /** True while the Terminal route is shown. Sessions are first created on the first visit. */
  visible: boolean;
  /**
   * App-owned chrome that sits above the webview (e.g. Update dialog).
   * Hides the native NSView immediately — MutationObserver alone races the first paint.
   */
  chromeObscured?: boolean;
  /** When set, workspace label + tabs render into the app topbar instead of the page. */
  headerSlot?: HTMLElement | null;
  /**
   * When false, delay session bootstrap (App still awaiting `take_restart_state`).
   * Defaults to true so unit tests init immediately.
   */
  allowBootstrap?: boolean;
  /** When set, create these tabs (title + cwd) instead of a single default. */
  restartBootstrap?: RestartSnapshot | null;
  /** Live tab title/cwd for Install & Restart persistence. */
  onRestartSnapshot?: (snapshot: RestartSnapshot) => void;
};

export function TerminalPage({
  visible,
  chromeObscured = false,
  headerSlot = null,
  allowBootstrap = true,
  restartBootstrap = null,
  onRestartSnapshot,
}: TerminalPageProps) {
  const [tabs, setTabs] = useState<TabInfo[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [status, setStatus] = useState<Status>(null);
  const [ready, setReady] = useState(false);
  const [prefs, setPrefs] = useState<TerminalPrefs | null>(null);
  const [prefsOpen, setPrefsOpen] = useState(false);
  const [prefsTab, setPrefsTab] = useState<"appearance" | "settings">("appearance");
  const [previewPath, setPreviewPath] = useState<string | null>(null);
  const [treeWidth, setTreeWidth] = useState(DEFAULT_TREE_WIDTH);
  const [previewWidth, setPreviewWidth] = useState(DEFAULT_PREVIEW_WIDTH);
  /** null = probing with a measure pane; true = macOS native; false = web xterm fallback. */
  const [nativeGrid, setNativeGrid] = useState<boolean | null>(null);
  const [askPaste, setAskPaste] = useState(false);
  const workspaceRef = useRef<HTMLDivElement | null>(null);
  const panesRef = useRef<HTMLDivElement | null>(null);
  const tabIds = useRef<Set<string>>(new Set());
  const tabsRef = useRef<TabInfo[]>([]);
  const initStarted = useRef(false);
  const prefsRef = useRef<TerminalPrefs | null>(null);
  prefsRef.current = prefs;
  const activeIdRef = useRef<string | null>(null);
  activeIdRef.current = activeId;
  const saveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const onRestartSnapshotRef = useRef(onRestartSnapshot);
  onRestartSnapshotRef.current = onRestartSnapshot;

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let dead = false;
    void listenTerminalClipboardAsk((event) => {
      if (event.id && event.id === activeIdRef.current) setAskPaste(true);
    }).then((stop) => {
      if (dead) stop();
      else unlisten = stop;
    });
    return () => {
      dead = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const theme = prefsRef.current?.theme ?? DEFAULT_THEME;
    const ansi = ansiPaletteHex(theme);
    const activeCwd =
      tabsRef.current.find((t) => t.id === activeId)?.cwd ?? "";
    const hiddenBounds = {
      visible: false,
      x: 0,
      y: 0,
      width: 0,
      height: 0,
      viewportHeight: window.innerHeight,
      sessionId: "",
      cwd: activeCwd || "",
      fontFamily: theme.fontFamily,
      fontSize: theme.fontSize,
      foreground: theme.foreground,
      background: theme.background,
      cursor: theme.cursor,
      ansi,
      clipboardAccess: clipboardAccessOf(prefsRef.current?.clipboardAccess),
    };
    let lastKey = "";
    const report = () => {
      const obscured =
        chromeObscured ||
        askPaste ||
        prefsOpen ||
        document.querySelector(".modalBackdrop") != null;
      // Prefer the panes box itself — empty abspos hosts can under-report width in WKWebView,
      // which shrinks PTY cols and leaves Cursor/Grok agent UI in a half-width scroll column.
      const panes = panesRef.current;
      const host = panes?.querySelector(".xtermPane.isActive");
      const paneRect = panes?.getBoundingClientRect();
      const hostRect = host?.getBoundingClientRect();
      const rect =
        paneRect && paneRect.width > 1 && paneRect.height > 1
          ? paneRect
          : hostRect && hostRect.width > 1 && hostRect.height > 1
            ? hostRect
            : null;
      const show =
        visible &&
        !!activeId &&
        !obscured &&
        !!rect &&
        rect.width > 1 &&
        rect.height > 1;
      const cwd =
        tabsRef.current.find((t) => t.id === activeId)?.cwd ?? "";
      const bounds = show
        ? {
            visible: true,
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            viewportHeight: window.innerHeight,
            sessionId: activeId,
            cwd: cwd || "",
            fontFamily: theme.fontFamily,
            fontSize: theme.fontSize,
            foreground: theme.foreground,
            background: theme.background,
            cursor: theme.cursor,
            ansi,
            clipboardAccess: clipboardAccessOf(prefsRef.current?.clipboardAccess),
          }
        : { ...hiddenBounds, sessionId: activeId ?? "" };
      // Skip identical IPC — MutationObserver/rAF used to spam Ghostty set_size/focus every frame.
      const key = [
        bounds.visible,
        Math.round(bounds.x),
        Math.round(bounds.y),
        Math.round(bounds.width),
        Math.round(bounds.height),
        bounds.viewportHeight,
        bounds.sessionId,
        bounds.cwd,
        bounds.fontSize,
        bounds.background,
        bounds.clipboardAccess,
        obscured,
      ].join("|");
      if (key === lastKey) return;
      lastKey = key;
      void setTerminalSurface(bounds).then(
        (owns) => {
          // Sticky once native succeeds so modal hide (still owns=true) does not remount xterm.
          // If the first probe returns false (Ghostty failed), stay on web fallback.
          setNativeGrid((prev) => (prev === true ? true : owns));
        },
        () => {
          setNativeGrid((prev) => (prev === true ? true : false));
        },
      );
    };
    let raf = 0;
    const schedule = () => {
      if (raf) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        report();
      });
    };
    report();
    const frame = requestAnimationFrame(report);
    const root = panesRef.current;
    const observer =
      root && typeof ResizeObserver !== "undefined" ? new ResizeObserver(schedule) : null;
    if (observer && root) observer.observe(root);
    // The native grid is a sibling NSView over the webview — it must track the
    // pane on scroll as well as resize, or it drifts and looks like a floating overlay.
    window.addEventListener("resize", schedule);
    document.addEventListener("scroll", schedule, true);
    const vv = window.visualViewport;
    vv?.addEventListener("resize", schedule);
    vv?.addEventListener("scroll", schedule);
    // Update dialog (and any other .modalBackdrop) mounts outside this page's
    // state — watch the DOM so the native grid hides above the webview modal.
    const modals =
      typeof MutationObserver !== "undefined"
        ? new MutationObserver(schedule)
        : null;
    modals?.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["class"],
    });
    return () => {
      cancelAnimationFrame(frame);
      if (raf) cancelAnimationFrame(raf);
      observer?.disconnect();
      modals?.disconnect();
      window.removeEventListener("resize", schedule);
      document.removeEventListener("scroll", schedule, true);
      vv?.removeEventListener("resize", schedule);
      vv?.removeEventListener("scroll", schedule);
      void setTerminalSurface(hiddenBounds);
    };
  }, [
    visible,
    chromeObscured,
    activeId,
    prefsOpen,
    askPaste,
    treeWidth,
    previewWidth,
    previewPath,
    prefs?.theme,
    prefs?.clipboardAccess,
    nativeGrid,
  ]);

  const emitSnapshot = useCallback(() => {
    const cb = onRestartSnapshotRef.current;
    if (!cb) return;
    const list = tabsRef.current;
    const activeIndex = Math.max(
      0,
      list.findIndex((t) => t.id === activeIdRef.current),
    );
    cb({
      terminals: list.map((t) => ({ title: t.title, cwd: t.cwd })),
      activeIndex: list.length === 0 ? 0 : activeIndex,
    });
  }, []);

  /** Apply prefs and `cd` the active tab when workspace folder changes. */
  const applyPrefs = useCallback(
    (next: TerminalPrefs) => {
      const prev = prefsRef.current;
      prefsRef.current = next;
      setPrefs(next);
      if (prev && prev.workspaceCwd !== next.workspaceCwd) {
        setPreviewPath(null);
        const id = activeIdRef.current;
        if (id) {
          const cwd = next.workspaceCwd;
          tabsRef.current = tabsRef.current.map((t) => (t.id === id ? { ...t, cwd } : t));
          setTabs(tabsRef.current);
          emitSnapshot();
          void terminalCd(id, cwd).catch((e) =>
            setStatus({ kind: "error", text: errorText(e) }),
          );
        }
      }
    },
    [emitSnapshot],
  );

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

  const patchPrefs = (patch: Partial<TerminalPrefs>) => {
    const base = prefsRef.current;
    if (!base) return;
    const next = { ...base, ...patch };
    prefsRef.current = next;
    setPrefs(next);
    if (saveTimer.current) clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(flushSave, 300);
  };

  const changeTheme = (theme: TerminalTheme) => patchPrefs({ theme });

  const changeWorkbenchTheme = (id: string) => patchPrefs({ workbenchThemeId: id });
  const changeEditorTheme = (id: string) => patchPrefs({ editorThemeId: id });

  // Workbench tokens paint the shell, header, and file explorer — not the xterm pane.
  useEffect(() => {
    if (!prefs) return;
    const id = prefs.workbenchThemeId ?? DEFAULT_THEME_PRESET_ID;
    const preset = getThemePreset(id) ?? getThemePreset(DEFAULT_THEME_PRESET_ID)!;
    const vars = workbenchCssVars(preset.workbench);
    const root = document.documentElement;
    for (const [key, value] of Object.entries(vars)) {
      root.style.setProperty(key, value);
    }
    return () => {
      for (const key of Object.keys(vars)) root.style.removeProperty(key);
    };
  }, [prefs]);

  useEffect(
    () => () => {
      if (saveTimer.current) {
        clearTimeout(saveTimer.current);
        flushSave();
      }
    },
    [flushSave],
  );

  const addTab = useCallback(
    (session: TabInfo) => {
      tabIds.current.add(session.id);
      if (!tabsRef.current.some((t) => t.id === session.id)) {
        tabsRef.current = [...tabsRef.current, session];
        setTabs(tabsRef.current);
      }
      setActiveId(session.id);
      // activeIdRef updates after render; snapshot after microtask via effect below
    },
    [],
  );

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
      const cwd = prefsRef.current?.workspaceCwd ?? null;
      addTab({ ...session, cwd });
      setStatus(null);
    } catch (e) {
      setStatus({ kind: "error", text: errorText(e) });
    }
  }, [addTab]);

  // Prefs load once on mount so Preferences… (Paiku/Help menu) works before Terminal is visited.
  useEffect(() => {
    void getTerminalPrefs()
      .then((p) => {
        prefsRef.current = p;
        setPrefs(p);
      })
      .catch((e) => setStatus({ kind: "error", text: errorText(e) }));
  }, []);

  useEffect(() => {
    emitSnapshot();
  }, [tabs, activeId, emitSnapshot]);

  // Restore existing sessions (or auto-create / restart bootstrap) exactly once,
  // on the first time the page becomes visible after restart state is settled.
  useEffect(() => {
    if (!visible || initStarted.current || !allowBootstrap) return;
    initStarted.current = true;
    void (async () => {
      try {
        try {
          const p = await getTerminalPrefs();
          prefsRef.current = p;
          setPrefs(p);
        } catch (e) {
          setStatus({ kind: "error", text: errorText(e) });
        }
        if (restartBootstrap && restartBootstrap.terminals.length > 0) {
          const created: TabInfo[] = [];
          for (const t of restartBootstrap.terminals) {
            const session = await terminalCreate(80, 24);
            const tab: TabInfo = { id: session.id, title: t.title, cwd: t.cwd };
            tabIds.current.add(tab.id);
            created.push(tab);
            if (t.cwd != null) {
              try {
                await terminalCd(session.id, t.cwd);
              } catch (e) {
                setStatus({ kind: "error", text: errorText(e) });
              }
            }
          }
          tabsRef.current = created;
          setTabs(created);
          const idx = Math.min(
            Math.max(0, restartBootstrap.activeIndex),
            Math.max(0, created.length - 1),
          );
          setActiveId(created[idx]?.id ?? null);
        } else {
          const existing = await terminalList();
          if (existing.length > 0) {
            const mapped: TabInfo[] = existing.map((s) => ({
              ...s,
              cwd: prefsRef.current?.workspaceCwd ?? null,
            }));
            existing.forEach((s) => tabIds.current.add(s.id));
            tabsRef.current = mapped;
            setTabs(mapped);
            setActiveId(mapped[0].id);
          } else {
            await create();
          }
        }
      } catch (e) {
        setStatus({ kind: "error", text: errorText(e) });
      } finally {
        setReady(true);
      }
    })();
  }, [visible, create, restartBootstrap, allowBootstrap]);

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

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listenOpenPreferences(() => setPrefsOpen(true)).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!prefsOpen) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setPrefsOpen(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [prefsOpen]);

  const close = async (id: string) => {
    removeTab(id);
    try {
      await terminalClose(id);
    } catch (e) {
      setStatus({ kind: "error", text: errorText(e) });
    }
  };

  const workspaceLabel = folderDisplayName(prefs?.workspaceCwd ?? null);
  const termChromeStyle = prefs ? chromeCssVars(chromeTokens(prefs.theme)) : undefined;
  const editorStyle = (() => {
    if (!prefs) return undefined;
    const id = prefs.editorThemeId ?? DEFAULT_THEME_PRESET_ID;
    const preset = getThemePreset(id) ?? getThemePreset(DEFAULT_THEME_PRESET_ID)!;
    return editorCssVars(preset.editor) as CSSProperties;
  })();

  const headerChrome = (
    <div className="terminalHeaderChrome">
      <span
        className="terminalCwd"
        data-testid="terminal-cwd"
        title={prefs?.workspaceCwd ?? "Home"}
      >
        {workspaceLabel}
      </span>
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
        <p
          className={status?.kind === "error" ? "terminalStatus error" : "terminalStatus"}
          role={status?.kind === "error" ? "alert" : "status"}
        >
          {status?.text ?? ""}
        </p>
        <div className="terminalWorkspace" ref={workspaceRef}>
          <div
            className="fileTreeColumn"
            style={{
              width: prefs?.fileTreeOpen ?? true ? treeWidth : 36,
              flex: "none",
            }}
          >
            <FileTree
              workspaceCwd={prefs?.workspaceCwd ?? null}
              open={prefs?.fileTreeOpen ?? true}
              onToggleOpen={toggleFileTree}
              selectedPath={previewPath}
              onSelectFile={setPreviewPath}
            />
          </div>
          <PaneSplitter
            aria-label={
              previewPath ? "Resize file tree" : "Resize file tree and terminal"
            }
            onDrag={(dx) => {
              const workspaceW = workspaceRef.current?.clientWidth ?? 0;
              const reserved =
                (previewPath ? previewWidth : 0) + MIN_TERMINAL;
              const maxTree = Math.max(MIN_TREE, workspaceW - reserved);
              setTreeWidth((w) => clamp(w + dx, MIN_TREE, maxTree));
            }}
          />
          {previewPath ? (
            <>
              <div
                className="filePreviewColumn"
                style={{ width: previewWidth, flex: "none" }}
              >
                <FilePreview
                  relativePath={previewPath}
                  onClose={() => setPreviewPath(null)}
                  canAddToTerminal={Boolean(activeId)}
                  onAddToTerminal={(ref) => {
                    if (!activeId) return;
                    void terminalWrite(activeId, `${ref} `);
                  }}
                  style={editorStyle}
                />
              </div>
              <PaneSplitter
                aria-label="Resize preview and terminal"
                onDrag={(dx) => {
                  const workspaceW = workspaceRef.current?.clientWidth ?? 0;
                  const reserved = treeWidth + MIN_TERMINAL;
                  const maxPreview = Math.max(MIN_PREVIEW, workspaceW - reserved);
                  setPreviewWidth((w) => clamp(w + dx, MIN_PREVIEW, maxPreview));
                }}
              />
            </>
          ) : null}
          <div
            className="terminalMainColumn"
            style={
              {
                flex: 1,
                minWidth: MIN_TERMINAL,
                ...termChromeStyle,
              } as CSSProperties
            }
          >
            {activeId ? (
              <div className="terminalBody">
                <div className="terminalPanes" ref={panesRef}>
                  {tabs.map((t) =>
                    nativeGrid === false ? (
                      <Suspense
                        key={t.id}
                        fallback={
                          <div
                            className={["xtermPane", t.id === activeId ? "isActive" : ""]
                              .filter(Boolean)
                              .join(" ")}
                            hidden={t.id !== activeId}
                            data-testid="terminal-pane"
                            data-session={t.id}
                          />
                        }
                      >
                        <XtermPane
                          sessionId={t.id}
                          active={t.id === activeId}
                          theme={prefs?.theme ?? DEFAULT_THEME}
                          clipboardAccess={clipboardAccessOf(prefs?.clipboardAccess)}
                          onAllowClipboardApp={() => patchPrefs({ clipboardAccess: "allow" })}
                        />
                      </Suspense>
                    ) : (
                      // Probe + native measure host — no @xterm on the macOS path.
                      <div
                        key={t.id}
                        className={[
                          "xtermPane",
                          "isNativeHost",
                          t.id === activeId ? "isActive" : "",
                        ]
                          .filter(Boolean)
                          .join(" ")}
                        hidden={t.id !== activeId}
                        data-testid="terminal-pane"
                        data-session={t.id}
                      />
                    ),
                  )}
                  {askPaste ? (
                    <div
                      className="clipboardPrompt"
                      role="dialog"
                      aria-label="Clipboard permission"
                    >
                      <p>Paste into the terminal?</p>
                      <button
                        type="button"
                        onClick={() => {
                          setAskPaste(false);
                          if (activeId) void terminalSurfacePaste(activeId);
                        }}
                      >
                        Allow once
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setAskPaste(false);
                          patchPrefs({ clipboardAccess: "allow" });
                          if (activeId) void terminalSurfacePaste(activeId);
                        }}
                      >
                        Allow this app
                      </button>
                      <button type="button" onClick={() => setAskPaste(false)}>
                        Don't allow
                      </button>
                    </div>
                  ) : null}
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
      {prefsOpen && prefs ? (
        <div
          className="modalBackdrop"
          onClick={() => {
            setPrefsOpen(false);
            setPrefsTab("appearance");
          }}
        >
          <div
            className="modal preferencesModal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="preferences-title"
            onClick={(event) => event.stopPropagation()}
          >
            <h2 id="preferences-title">Preferences</h2>
            <div className="prefsTabs" role="tablist" aria-label="Preferences">
              <button
                type="button"
                role="tab"
                id="prefs-tab-appearance"
                aria-controls="prefs-panel-appearance"
                aria-selected={prefsTab === "appearance"}
                tabIndex={prefsTab === "appearance" ? 0 : -1}
                onClick={() => setPrefsTab("appearance")}
              >
                Appearance
              </button>
              <button
                type="button"
                role="tab"
                id="prefs-tab-settings"
                aria-controls="prefs-panel-settings"
                aria-selected={prefsTab === "settings"}
                tabIndex={prefsTab === "settings" ? 0 : -1}
                onClick={() => setPrefsTab("settings")}
              >
                Settings
              </button>
            </div>
            <div
              role="tabpanel"
              id="prefs-panel-appearance"
              aria-labelledby="prefs-tab-appearance"
              hidden={prefsTab !== "appearance"}
            >
              <p className="modalCopy">Workbench, editor, and terminal themes</p>
              <ThemePreferences
                workbenchThemeId={prefs.workbenchThemeId ?? DEFAULT_THEME_PRESET_ID}
                editorThemeId={prefs.editorThemeId ?? DEFAULT_THEME_PRESET_ID}
                terminalTheme={prefs.theme}
                onWorkbenchChange={changeWorkbenchTheme}
                onEditorChange={changeEditorTheme}
                onTerminalChange={changeTheme}
              />
            </div>
            <div
              role="tabpanel"
              id="prefs-panel-settings"
              aria-labelledby="prefs-tab-settings"
              hidden={prefsTab !== "settings"}
            >
              <p className="modalCopy">Clipboard access for every terminal</p>
              <label className="themeField">
                <span>Clipboard</span>
                <select
                  aria-label="Clipboard"
                  value={clipboardAccessOf(prefs.clipboardAccess)}
                  onChange={(e) =>
                    patchPrefs({
                      clipboardAccess: clipboardAccessOf(e.target.value),
                    })
                  }
                >
                  <option value="ask">Ask</option>
                  <option value="allow">Allow this app</option>
                  <option value="deny">Don't allow</option>
                </select>
              </label>
              <p className="themeLayerHint">
                Ask shows Allow once and Allow this app when you paste, or when a program in the
                terminal wants the clipboard. Allow this app skips the prompt.
              </p>
            </div>
            <div className="modalActions">
              <button
                type="button"
                onClick={() => {
                  setPrefsOpen(false);
                  setPrefsTab("appearance");
                }}
              >
                Done
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </>
  );
}

/** Basename of a workspace path, or `Home` when unset. */
export function folderDisplayName(cwd: string | null): string {
  if (!cwd) return "Home";
  const parts = cwd.replace(/\\/g, "/").split("/").filter(Boolean);
  return parts[parts.length - 1] || cwd;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
