import { useEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { terminalResize, terminalWrite } from "../lib/tauriApi";
import { listenTerminalData } from "../lib/terminalEvents";
import type { TerminalTheme } from "../lib/tauriApi";
import { toXtermTheme } from "../lib/terminalTheme";

type Props = { sessionId: string; active: boolean; theme: TerminalTheme };

type ContextMenuState = { x: number; y: number; hasSelection: boolean } | null;

export function XtermPane({ sessionId, active, theme }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const listenReadyRef = useRef(false);
  const activeRef = useRef(active);
  activeRef.current = active;
  const themeRef = useRef(theme);
  themeRef.current = theme;
  const [contextMenu, setContextMenu] = useState<ContextMenuState>(null);

  useEffect(() => {
    const t = themeRef.current;
    const term = new Terminal({
      cursorBlink: true,
      cursorStyle: "block",
      fontFamily: t.fontFamily,
      fontSize: t.fontSize,
      lineHeight: 1.25,
      theme: toXtermTheme(t),
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(containerRef.current!);
    try {
      fit.fit();
    } catch {
      // Container may be hidden (zero size); refit happens when it becomes visible.
    }
    term.attachCustomKeyEventHandler((ev) => {
      const meta = ev.metaKey || ev.ctrlKey;
      if (ev.type !== "keydown" || !meta) return true;
      const key = ev.key.toLowerCase();
      if (key === "c" && term.hasSelection()) {
        const text = term.getSelection();
        void navigator.clipboard.writeText(text);
        ev.preventDefault();
        return false;
      }
      if (key === "v") {
        ev.preventDefault();
        void navigator.clipboard.readText().then((text) => {
          if (text) void terminalWrite(sessionId, text);
        });
        return false;
      }
      return true;
    });
    const subData = term.onData((data) => {
      void terminalWrite(sessionId, data);
    });
    let unlisten: (() => void) | undefined;
    let disposed = false;
    listenReadyRef.current = false;
    void listenTerminalData((payload) => {
      if (payload.id === sessionId) term.write(payload.data);
    }).then((u) => {
      if (disposed) {
        u();
        return;
      }
      unlisten = u;
      listenReadyRef.current = true;
      void terminalResize(sessionId, term.cols, term.rows);
    });
    termRef.current = term;
    fitRef.current = fit;
    return () => {
      disposed = true;
      listenReadyRef.current = false;
      subData.dispose();
      unlisten?.();
      term.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
  }, [sessionId]);

  // Apply theme changes live; refit since font metrics may change cell size.
  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    term.options.fontFamily = theme.fontFamily;
    term.options.fontSize = theme.fontSize;
    term.options.cursorStyle = "block";
    term.options.cursorBlink = true;
    term.options.theme = toXtermTheme(theme);
    if (!activeRef.current) return;
    try {
      fitRef.current?.fit();
    } catch {
      /* hidden */
    }
    if (listenReadyRef.current) {
      void terminalResize(sessionId, term.cols, term.rows);
    }
  }, [theme, sessionId]);

  useEffect(() => {
    if (!active) return;
    const fit = fitRef.current;
    const term = termRef.current;
    if (!fit || !term) return;
    try {
      fit.fit();
    } catch {
      /* hidden */
    }
    if (listenReadyRef.current) {
      void terminalResize(sessionId, term.cols, term.rows);
    }
    term.focus();
  }, [active, sessionId]);

  useEffect(() => {
    const refit = () => {
      if (!activeRef.current || !fitRef.current || !termRef.current) return;
      const el = containerRef.current;
      if (!el || el.clientWidth === 0 || el.clientHeight === 0) return;
      try {
        fitRef.current.fit();
      } catch {
        return;
      }
      if (listenReadyRef.current) {
        void terminalResize(sessionId, termRef.current.cols, termRef.current.rows);
      }
    };
    window.addEventListener("resize", refit);
    // Also refit when the Terminal page itself is re-shown after being display:none.
    const observer =
      typeof ResizeObserver !== "undefined" && containerRef.current
        ? new ResizeObserver(refit)
        : null;
    if (observer && containerRef.current) observer.observe(containerRef.current);
    return () => {
      window.removeEventListener("resize", refit);
      observer?.disconnect();
    };
  }, [sessionId]);

  const closeContextMenu = () => setContextMenu(null);

  const onContextMenu = (ev: ReactMouseEvent) => {
    ev.preventDefault();
    const term = termRef.current;
    setContextMenu({
      x: ev.clientX,
      y: ev.clientY,
      hasSelection: term?.hasSelection() ?? false,
    });
  };

  const onCopySelection = () => {
    const term = termRef.current;
    if (!term?.hasSelection()) return;
    void navigator.clipboard.writeText(term.getSelection());
    closeContextMenu();
  };

  const onPasteClipboard = () => {
    void navigator.clipboard.readText().then((text) => {
      if (text) void terminalWrite(sessionId, text);
    });
    closeContextMenu();
  };

  return (
    <div
      ref={containerRef}
      className={active ? "xtermPane isActive" : "xtermPane"}
      data-testid="terminal-pane"
      data-session={sessionId}
      hidden={!active}
      onPointerDown={() => {
        termRef.current?.focus();
      }}
      onClick={() => {
        closeContextMenu();
      }}
      onContextMenu={onContextMenu}
    >
      {contextMenu ? (
        <div
          className="xtermContextMenu"
          style={{ left: contextMenu.x, top: contextMenu.y }}
          role="menu"
          onClick={(e) => e.stopPropagation()}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            role="menuitem"
            disabled={!contextMenu.hasSelection}
            onClick={onCopySelection}
          >
            Copy
          </button>
          <button type="button" role="menuitem" onClick={onPasteClipboard}>
            Paste
          </button>
        </div>
      ) : null}
    </div>
  );
}
