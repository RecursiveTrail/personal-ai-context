import { useCallback, useEffect, useRef, useState } from "react";
import { listenTerminalExit } from "../lib/terminalEvents";
import { XtermPane } from "./XtermPane";
import {
  terminalClose,
  terminalCreate,
  terminalList,
  type TerminalSessionInfo,
} from "../lib/tauriApi";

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
  const tabIds = useRef<Set<string>>(new Set());
  const tabsRef = useRef<TerminalSessionInfo[]>([]);
  const initStarted = useRef(false);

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

  const close = async (id: string) => {
    removeTab(id);
    try {
      await terminalClose(id);
    } catch (e) {
      setStatus({ kind: "error", text: errorText(e) });
    }
  };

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
      <p
        className={status?.kind === "error" ? "terminalStatus error" : "terminalStatus"}
        role={status?.kind === "error" ? "alert" : "status"}
      >
        {status?.text ?? ""}
      </p>
      {activeId ? (
        <div className="terminalBody">
          <div className="terminalPanes">
            {tabs.map((t) => (
              <XtermPane key={t.id} sessionId={t.id} active={t.id === activeId} />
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
    </section>
  );
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
