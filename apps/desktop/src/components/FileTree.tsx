import { useCallback, useEffect, useState, type MouseEvent } from "react";
import {
  listWorkspaceDir,
  resolveWorkspacePath,
  revealWorkspacePath,
  writeClipboardText,
  type WorkspaceDirEntry,
} from "../lib/tauriApi";
import { detectOs, revealLabel } from "../lib/revealLabel";
import { joinAbsolutePath } from "../lib/workspacePath";

type Props = {
  workspaceCwd: string | null;
  open: boolean;
  onToggleOpen: () => void;
  selectedPath: string | null;
  onSelectFile: (path: string) => void;
};

type NodeState = {
  entries?: WorkspaceDirEntry[];
  loading?: boolean;
  error?: string;
};

type ContextMenuState = {
  path: string;
  x: number;
  y: number;
};

export function FileTree({
  workspaceCwd,
  open,
  onToggleOpen,
  selectedPath,
  onSelectFile,
}: Props) {
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set([""]));
  const [nodes, setNodes] = useState<Record<string, NodeState>>({});
  const [menu, setMenu] = useState<ContextMenuState | null>(null);

  const loadDir = useCallback(async (relativePath: string) => {
    setNodes((prev) => ({
      ...prev,
      [relativePath]: { ...prev[relativePath], loading: true, error: undefined },
    }));
    try {
      const entries = await listWorkspaceDir(relativePath);
      setNodes((prev) => ({
        ...prev,
        [relativePath]: { entries, loading: false },
      }));
    } catch (e) {
      setNodes((prev) => ({
        ...prev,
        [relativePath]: {
          loading: false,
          error: e instanceof Error ? e.message : String(e),
        },
      }));
    }
  }, []);

  useEffect(() => {
    setExpanded(new Set([""]));
    setNodes({});
    setMenu(null);
    if (workspaceCwd) void loadDir("");
  }, [workspaceCwd, loadDir]);

  useEffect(() => {
    if (!menu) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenu(null);
    };
    const onPointer = (e: globalThis.MouseEvent) => {
      const target = e.target as Element | null;
      if (target?.closest?.(".fileTreeMenu")) return;
      setMenu(null);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onPointer);
    };
  }, [menu]);

  const toggleDir = (path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else {
        next.add(path);
        if (!nodes[path]?.entries) void loadDir(path);
      }
      return next;
    });
  };

  const openContextMenu = (path: string, e: MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setMenu({ path, x: e.clientX, y: e.clientY });
  };

  const closeMenu = () => setMenu(null);

  const onCopyPath = async () => {
    if (!menu) return;
    const path = menu.path;
    closeMenu();
    await navigator.clipboard.writeText(path);
  };

  const onCopyAbsolutePath = async () => {
    if (!menu || !workspaceCwd) return;
    const relative = menu.path;
    // Write during the click. WKWebView rejects clipboard writes that start
    // after the resolve round-trip, so Copy Absolute Path used to do nothing.
    const immediate = joinAbsolutePath(workspaceCwd, relative);
    let webWrite: Promise<boolean>;
    try {
      webWrite = navigator.clipboard.writeText(immediate).then(
        () => true,
        () => false,
      );
    } catch {
      webWrite = Promise.resolve(false);
    }
    closeMenu();
    let text = immediate;
    try {
      const resolved = await resolveWorkspacePath(relative);
      if (resolved) text = resolved;
    } catch {
      text = immediate;
    }
    const webOk = await webWrite;
    if (webOk && text === immediate) return;
    try {
      await writeClipboardText(text);
    } catch {
      // The click-time write already copied `immediate` when it succeeded.
    }
  };

  const onReveal = async () => {
    if (!menu) return;
    const path = menu.path;
    closeMenu();
    await revealWorkspacePath(path);
  };

  const revealText = revealLabel(detectOs());

  return (
    <aside
      className={open ? "fileTreeSidebar" : "fileTreeSidebar isCollapsed"}
      aria-label="Workspace files"
    >
      <div className="fileTreeHeader">
        {open ? <span>Files</span> : null}
        <button
          type="button"
          aria-expanded={open}
          aria-label={open ? "Collapse file tree" : "Expand file tree"}
          onClick={onToggleOpen}
        >
          {open ? "⟨" : "⟩"}
        </button>
      </div>
      {open ? (
        <div className="fileTreeBody">
          {!workspaceCwd ? (
            <p className="fileTreeEmpty">Open a folder to browse files.</p>
          ) : (
            <TreeLevel
              path=""
              nodes={nodes}
              expanded={expanded}
              selectedPath={selectedPath}
              onToggleDir={toggleDir}
              onSelectFile={onSelectFile}
              onContextMenu={openContextMenu}
            />
          )}
        </div>
      ) : null}
      {menu ? (
        <div
          className="fileTreeMenu"
          role="menu"
          style={{ left: menu.x, top: menu.y }}
        >
          <button type="button" role="menuitem" onClick={() => void onCopyPath()}>
            Copy Path
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => void onCopyAbsolutePath()}
          >
            Copy Absolute Path
          </button>
          <button type="button" role="menuitem" onClick={() => void onReveal()}>
            {revealText}
          </button>
        </div>
      ) : null}
    </aside>
  );
}

function TreeLevel({
  path,
  nodes,
  expanded,
  selectedPath,
  onToggleDir,
  onSelectFile,
  onContextMenu,
}: {
  path: string;
  nodes: Record<string, NodeState>;
  expanded: Set<string>;
  selectedPath: string | null;
  onToggleDir: (path: string) => void;
  onSelectFile: (path: string) => void;
  onContextMenu: (path: string, e: MouseEvent) => void;
}) {
  const node = nodes[path];
  if (node?.loading) return <p className="fileTreeEmpty">Loading…</p>;
  if (node?.error) return <p className="fileTreeEmpty">{node.error}</p>;
  const entries = node?.entries ?? [];
  if (entries.length === 0) return <p className="fileTreeEmpty">Empty</p>;

  return (
    <ul className="fileTreeList">
      {entries.map((entry) => (
        <li key={entry.path}>
          {entry.kind === "dir" ? (
            <>
              <button
                type="button"
                className="fileTreeRow"
                onClick={() => onToggleDir(entry.path)}
                onContextMenu={(e) => onContextMenu(entry.path, e)}
              >
                <span className="fileTreeChevron" aria-hidden>
                  {expanded.has(entry.path) ? "▾" : "▸"}
                </span>
                <span>{entry.name}</span>
              </button>
              {expanded.has(entry.path) ? (
                <TreeLevel
                  path={entry.path}
                  nodes={nodes}
                  expanded={expanded}
                  selectedPath={selectedPath}
                  onToggleDir={onToggleDir}
                  onSelectFile={onSelectFile}
                  onContextMenu={onContextMenu}
                />
              ) : null}
            </>
          ) : (
            <button
              type="button"
              className={
                selectedPath === entry.path ? "fileTreeRow isSelected" : "fileTreeRow"
              }
              onClick={() => onSelectFile(entry.path)}
              onContextMenu={(e) => onContextMenu(entry.path, e)}
            >
              <span className="fileTreeChevron" aria-hidden>
                {" "}
              </span>
              <span>{entry.name}</span>
            </button>
          )}
        </li>
      ))}
    </ul>
  );
}
