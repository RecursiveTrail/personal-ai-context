import { useEffect, useState } from "react";
import { readWorkspaceFile, type WorkspaceFileContent } from "../lib/tauriApi";
import { MarkdownViewer } from "./MarkdownViewer";

type Props = {
  relativePath: string;
  onClose: () => void;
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

function CodeView({ content }: { content: string }) {
  const lines = content.replace(/\n$/, "").split("\n");
  const gutterWidth = String(Math.max(lines.length, 1)).length;
  return (
    <pre className="fileCodeView" tabIndex={0}>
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

export function FilePreview({ relativePath, onClose }: Props) {
  const [content, setContent] = useState<WorkspaceFileContent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setContent(null);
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

  const isMarkdown = /\.md$/i.test(relativePath);
  const name = fileName(relativePath);

  return (
    <section className="filePreviewPane" aria-label="File preview">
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
              variant="editor"
            />
          ) : (
            <CodeView content={content.content} />
          )
        ) : null}
        {content?.kind === "binary" || content?.kind === "tooLarge" ? (
          <p className="filePreviewStatus">{content.message}</p>
        ) : null}
      </div>
    </section>
  );
}
