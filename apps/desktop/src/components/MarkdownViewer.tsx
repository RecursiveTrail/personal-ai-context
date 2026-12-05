import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";

type Props = {
  markdown: string;
  /** Accessible name for the preview region. */
  label?: string;
  /** `editor` = VS Code–style dark preview (file viewer); `desk` = light Skills UI. */
  variant?: "desk" | "editor";
};

/** Read-only Markdown renderer shared by Skills preview and file preview. */
export function MarkdownViewer({
  markdown,
  label = "Markdown preview",
  variant = "desk",
}: Props) {
  return (
    <div
      className={variant === "editor" ? "markdownViewer isEditor" : "markdownViewer"}
      role="region"
      aria-label={label}
    >
      <ReactMarkdown remarkPlugins={[remarkGfm]}>{markdown}</ReactMarkdown>
    </div>
  );
}
