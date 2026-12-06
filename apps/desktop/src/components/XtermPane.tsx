import { useEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import {
  readClipboardText,
  terminalResize,
  terminalWrite,
  writeClipboardText,
  type ClipboardAccess,
  type TerminalTheme,
} from "../lib/tauriApi";
import { listenTerminalData } from "../lib/terminalEvents";
import { osc52Reply, parseOsc52 } from "../lib/osc52";
import { toXtermTheme } from "../lib/terminalTheme";

type Props = {
  sessionId: string;
  active: boolean;
  theme: TerminalTheme;
  /** Defaults to allow so a pane still pastes when prefs have not loaded. */
  clipboardAccess?: ClipboardAccess;
  onAllowClipboardApp?: () => void;
  /** When false, the native grid owns PTY resize and this pane only mirrors output. */
  ptyResize?: boolean;
};

type ContextMenuState = { x: number; y: number; hasSelection: boolean } | null;

type PromptKind = "paste" | "read" | "write";

type ClipboardChoice = "once" | "app" | "deny";

function promptMessage(kind: PromptKind): string {
  if (kind === "write") return "A program in the terminal wants to copy to the clipboard.";
  if (kind === "read") return "A program in the terminal wants to read the clipboard.";
  return "Paste into the terminal?";
}

async function pasteIntoTerminal(term: Terminal) {
  try {
    const text = await readClipboardText();
    if (text) {
      term.paste(text);
      return;
    }
  } catch {
    // OS clipboard unavailable; the web API may show a Paste button.
  }
  try {
    const text = await navigator.clipboard.readText();
    if (text) term.paste(text);
  } catch {
    // Clipboard empty or denied.
  }
}

export function XtermPane({
  sessionId,
  active,
  theme,
  clipboardAccess = "allow",
  onAllowClipboardApp,
  ptyResize = true,
}: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const listenReadyRef = useRef(false);
  const activeRef = useRef(active);
  activeRef.current = active;
  const themeRef = useRef(theme);
  themeRef.current = theme;
  const accessRef = useRef(clipboardAccess);
  accessRef.current = clipboardAccess;
  const onAllowRef = useRef(onAllowClipboardApp);
  onAllowRef.current = onAllowClipboardApp;
  const ptyResizeRef = useRef(ptyResize);
  ptyResizeRef.current = ptyResize;
  const pendingRef = useRef<((choice: ClipboardChoice) => void) | null>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState>(null);
  const [prompt, setPrompt] = useState<PromptKind | null>(null);

  const requestAccess = (kind: PromptKind): Promise<ClipboardChoice> => {
    const mode = accessRef.current;
    if (mode === "allow") return Promise.resolve("once");
    if (mode === "deny") return Promise.resolve("deny");
    return new Promise((resolve) => {
      pendingRef.current?.("deny");
      pendingRef.current = resolve;
      setPrompt(kind);
    });
  };
  const requestAccessRef = useRef(requestAccess);
  requestAccessRef.current = requestAccess;

  const chooseClipboard = (choice: ClipboardChoice) => {
    const pending = pendingRef.current;
    pendingRef.current = null;
    setPrompt(null);
    pending?.(choice);
  };

  useEffect(
    () => () => {
      pendingRef.current?.("deny");
      pendingRef.current = null;
    },
    [],
  );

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
        // Do not preventDefault and do not call clipboard.readText().
        // readText() makes macOS WKWebView show a Paste button. Returning
        // false skips sending Ctrl+V to the PTY and lets the paste event fire.
        return false;
      }
      return true;
    });
    const onPaste = (ev: ClipboardEvent) => {
      if (!activeRef.current) return;
      const text = ev.clipboardData?.getData("text/plain");
      if (!text) return;
      ev.preventDefault();
      ev.stopPropagation();
      if (accessRef.current === "deny") return;
      if (accessRef.current === "allow") {
        term.paste(text);
        return;
      }
      void requestAccessRef.current("paste").then((choice) => {
        if (choice === "deny") return;
        if (choice === "app") onAllowRef.current?.();
        term.paste(text);
      });
    };
    const pasteTarget = containerRef.current;
    pasteTarget?.addEventListener("paste", onPaste, true);
    const osc = term.parser.registerOscHandler(52, (data) => {
      const parsed = parseOsc52(data);
      if (!parsed) return false;
      const kind: PromptKind = parsed.op === "read" ? "read" : "write";
      void requestAccessRef.current(kind).then(async (choice) => {
        if (choice === "deny") return;
        if (choice === "app") onAllowRef.current?.();
        if (parsed.op === "write") {
          try {
            await writeClipboardText(parsed.text);
          } catch {
            /* clipboard unavailable */
          }
          return;
        }
        try {
          const text = await readClipboardText();
          void terminalWrite(sessionId, osc52Reply(text));
        } catch {
          /* empty clipboard */
        }
      });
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
      if (ptyResizeRef.current) void terminalResize(sessionId, term.cols, term.rows);
    });
    termRef.current = term;
    fitRef.current = fit;
    return () => {
      disposed = true;
      listenReadyRef.current = false;
      pasteTarget?.removeEventListener("paste", onPaste, true);
      osc.dispose();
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
    if (listenReadyRef.current && ptyResizeRef.current) {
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
    if (listenReadyRef.current && ptyResizeRef.current) {
      void terminalResize(sessionId, term.cols, term.rows);
    }
    if (ptyResizeRef.current) term.focus();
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
      if (listenReadyRef.current && ptyResizeRef.current) {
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
    const term = termRef.current;
    closeContextMenu();
    if (!term) return;
    if (accessRef.current === "deny") return;
    if (accessRef.current === "allow") {
      void pasteIntoTerminal(term);
      return;
    }
    void requestAccess("paste").then((choice) => {
      if (choice === "deny") return;
      if (choice === "app") onAllowRef.current?.();
      void pasteIntoTerminal(term);
    });
  };

  const nativeHost = !ptyResize;

  return (
    <div
      ref={containerRef}
      className={[
        "xtermPane",
        active ? "isActive" : "",
        nativeHost ? "isNativeHost" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      data-testid="terminal-pane"
      data-session={sessionId}
      hidden={!active}
      onPointerDown={() => {
        if (ptyResize) termRef.current?.focus();
      }}
      onClick={() => {
        closeContextMenu();
      }}
      onContextMenu={onContextMenu}
    >
      {prompt ? (
        <div
          className="clipboardPrompt"
          role="dialog"
          aria-label="Clipboard permission"
          onPointerDown={(e) => e.stopPropagation()}
        >
          <p>{promptMessage(prompt)}</p>
          <button type="button" onClick={() => chooseClipboard("once")}>
            Allow once
          </button>
          <button type="button" onClick={() => chooseClipboard("app")}>
            Allow this app
          </button>
          <button type="button" onClick={() => chooseClipboard("deny")}>
            Don't allow
          </button>
        </div>
      ) : null}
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
