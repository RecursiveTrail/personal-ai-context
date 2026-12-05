import { useEffect, useState } from "react";
import { readWorkspaceFile, type WorkspaceFileContent } from "../lib/tauriApi";
import { MarkdownViewer } from "./MarkdownViewer";

type Props = {
  relativePath: string;
  onClose: () => void;
};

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

  return (
    <section className="filePreviewPane" aria-label="File preview">
      <div className="filePreviewHeader">
        <span className="filePreviewPath" title={relativePath}>
          {relativePath}
        </span>
        <button type="button" className="terminalStripBtn" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="filePreviewBody">
        {loading ? <p className="muted">Loading…</p> : null}
        {error ? (
          <p role="alert" className="error">
            {error}
          </p>
        ) : null}
        {content?.kind === "text" ? (
          isMarkdown ? (
            <MarkdownViewer markdown={content.content} label={`Preview of ${relativePath}`} />
          ) : (
            <pre>{content.content}</pre>
          )
        ) : null}
        {content?.kind === "binary" || content?.kind === "tooLarge" ? (
          <p className="muted">{content.message}</p>
        ) : null}
      </div>
    </section>
  );
}
