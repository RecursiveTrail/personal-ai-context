import { useCallback, useEffect, useRef, useState } from "react";
import { listenTerminalExit } from "../lib/terminalEvents";
import {
  terminalClose,
  terminalCreate,
  terminalList,
  type TerminalSessionInfo,
} from "../lib/tauriApi";

type Status = { kind: "info" | "error"; text: string } | null;

export function TerminalPage() {
  const [tabs, setTabs] = useState<TerminalSessionInfo[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [status, setStatus] = useState<Status>(null);
  const [ready, setReady] = useState(false);
  const tabIds = useRef<Set<string>>(new Set());
  const initStarted = useRef(false);

  const addTab = useCallback((session: TerminalSessionInfo) => {
    tabIds.current.add(session.id);
    setTabs((prev) => (prev.some((t) => t.id === session.id) ? prev : [...prev, session]));
    setActiveId(session.id);
  }, []);

  const removeTab = useCallback((id: string) => {
    tabIds.current.delete(id);
    setTabs((prev) => {
      const index = prev.findIndex((t) => t.id === id);
      if (index === -1) return prev;
      const next = prev.filter((t) => t.id !== id);
      setActiveId((current) =>
        current === id ? (next[Math.min(index, next.length - 1)]?.id ?? null) : current,
      );
      return next;
    });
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

  // Restore existing sessions (or auto-create one) exactly once, even under StrictMode.
  useEffect(() => {
    if (initStarted.current) return;
    initStarted.current = true;
    void (async () => {
      try {
        const existing = await terminalList();
        if (existing.length > 0) {
          existing.forEach((s) => tabIds.current.add(s.id));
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
  }, [create]);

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
          <div className="terminalPane" data-testid="terminal-pane" data-session={activeId} />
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
