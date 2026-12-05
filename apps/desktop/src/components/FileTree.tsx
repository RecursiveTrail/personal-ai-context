import { useCallback, useEffect, useState } from "react";
import { listWorkspaceDir, type WorkspaceDirEntry } from "../lib/tauriApi";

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

export function FileTree({
  workspaceCwd,
  open,
  onToggleOpen,
  selectedPath,
  onSelectFile,
}: Props) {
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set([""]));
  const [nodes, setNodes] = useState<Record<string, NodeState>>({});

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
    if (workspaceCwd) void loadDir("");
  }, [workspaceCwd, loadDir]);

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
            />
          )}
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
}: {
  path: string;
  nodes: Record<string, NodeState>;
  expanded: Set<string>;
  selectedPath: string | null;
  onToggleDir: (path: string) => void;
  onSelectFile: (path: string) => void;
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
