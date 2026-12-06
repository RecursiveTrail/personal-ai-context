import { useEffect, useRef, useState, type CSSProperties } from "react";
import { formatLineRef, lineRangeFromSelection, lineRangeFromSourceLines } from "../lib/lineRef";
import { readWorkspaceFile, type WorkspaceFileContent } from "../lib/tauriApi";
import { MarkdownViewer } from "./MarkdownViewer";

type Props = {
  relativePath: string;
  onClose: () => void;
  onAddToTerminal?: (ref: string) => void;
  canAddToTerminal?: boolean;
  style?: CSSProperties;
};

function fileName(path: string): string {
  const parts = path.replace(/\\/g, "/").split("/");
  return parts[parts.length - 1] || path;
}

function languageHint(path: string): string {
  const ext = path.includes(".") ? path.split(".").pop()!.toLowerCase() : "";
  const map: Record<string, string> = {
    md: "Markdown",
    ts: "TypeScript",
    tsx: "TypeScript React",
    js: "JavaScript",
    jsx: "JavaScript React",
    json: "JSON",
    rs: "Rust",
    py: "Python",
    css: "CSS",
    html: "HTML",
    sh: "Shell",
    toml: "TOML",
    yaml: "YAML",
    yml: "YAML",
    txt: "Plain Text",
  };
  return map[ext] ?? (ext ? ext.toUpperCase() : "Text");
}

function CodeView({
  content,
  onMouseUp,
}: {
  content: string;
  onMouseUp: (root: HTMLElement) => void;
}) {
  const lines = content.replace(/\n$/, "").split("\n");
  const gutterWidth = String(Math.max(lines.length, 1)).length;
  return (
    <pre
      className="fileCodeView"
      tabIndex={0}
      onMouseUp={(e) => onMouseUp(e.currentTarget)}
    >
      <code>
        {lines.map((line, index) => (
          <div key={index} className="fileCodeLine">
            <span className="fileCodeGutter" style={{ width: `${gutterWidth + 1}ch` }}>
              {index + 1}
            </span>
            <span className="fileCodeText">{line.length ? line : " "}</span>
          </div>
        ))}
      </code>
    </pre>
  );
}

export function FilePreview({
  relativePath,
  onClose,
  onAddToTerminal,
  canAddToTerminal = false,
  style,
}: Props) {
  const [content, setContent] = useState<WorkspaceFileContent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [selection, setSelection] = useState<{ start: number; end: number } | null>(null);
  const paneRef = useRef<HTMLElement | null>(null);
  const toolbarRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setContent(null);
    setSelection(null);
    void readWorkspaceFile(relativePath)
      .then((result) => {
        if (!cancelled) {
          setContent(result);
          setLoading(false);
        }
      })
      .catch((e) => {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : String(e));
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [relativePath]);

  useEffect(() => {
    if (!selection) return;

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setSelection(null);
    };

    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (toolbarRef.current?.contains(target)) return;
      if (paneRef.current?.contains(target)) {
        const body = paneRef.current.querySelector(".filePreviewBody");
        if (body?.contains(target)) return;
      }
      setSelection(null);
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("mousedown", onPointerDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("mousedown", onPointerDown);
    };
  }, [selection]);

  const isMarkdown = /\.md$/i.test(relativePath);
  const name = fileName(relativePath);
  const lineRef = selection
    ? formatLineRef(relativePath, selection.start, selection.end)
    : null;

  const handleCodeMouseUp = (root: HTMLElement) => {
    const range = lineRangeFromSelection(root, window.getSelection());
    setSelection(range);
  };

  const handleMarkdownMouseUp = (root: HTMLElement) => {
    setSelection(lineRangeFromSourceLines(root, window.getSelection()));
  };

  const handleCopy = () => {
    if (!lineRef) return;
    void navigator.clipboard.writeText(lineRef);
  };

  const handleAdd = () => {
    if (!lineRef || !canAddToTerminal) return;
    onAddToTerminal?.(lineRef);
  };

  return (
    <section
      ref={paneRef}
      className="filePreviewPane"
      aria-label="File preview"
      style={style}
    >
      <div className="filePreviewTabBar" role="tablist" aria-label="Open files">
        <div className="filePreviewTab isActive" role="tab" aria-selected title={relativePath}>
          <span className="filePreviewTabName">{name}</span>
          <button
            type="button"
            className="filePreviewTabClose"
            aria-label={`Close ${name}`}
            onClick={onClose}
          >
            ×
          </button>
        </div>
      </div>
      <div className="filePreviewBreadcrumb">
        <span className="filePreviewPath" title={relativePath}>
          {relativePath}
        </span>
        <span className="filePreviewLang">{languageHint(relativePath)}</span>
      </div>
      <div className="filePreviewContent">
        <div className={isMarkdown ? "filePreviewBody isMarkdown" : "filePreviewBody isCode"}>
          {loading ? <p className="filePreviewStatus">Loading…</p> : null}
          {error ? (
            <p role="alert" className="filePreviewStatus isError">
              {error}
            </p>
          ) : null}
          {content?.kind === "text" ? (
            isMarkdown ? (
              <MarkdownViewer
                markdown={content.content}
                label={`Preview of ${relativePath}`}
                variant="desk"
                onMouseUp={(e) => handleMarkdownMouseUp(e.currentTarget)}
              />
            ) : (
              <CodeView content={content.content} onMouseUp={handleCodeMouseUp} />
            )
          ) : null}
          {content?.kind === "binary" || content?.kind === "tooLarge" ? (
            <p className="filePreviewStatus">{content.message}</p>
          ) : null}
        </div>
        {selection && lineRef && content?.kind === "text" ? (
          <div
            ref={toolbarRef}
            className="selectionToolbar"
            role="toolbar"
            aria-label="Selection actions"
          >
            <span
              className="selectionToolbarRef"
              title={isMarkdown ? "Approximate source lines" : relativePath}
            >
              {isMarkdown ? `≈ ${lineRef}` : lineRef}
            </span>
            <button
              type="button"
              disabled={!canAddToTerminal}
              onClick={handleAdd}
            >
              Add to Terminal
            </button>
            <button type="button" onClick={handleCopy}>
              Copy
            </button>
          </div>
        ) : null}
      </div>
    </section>
  );
}
