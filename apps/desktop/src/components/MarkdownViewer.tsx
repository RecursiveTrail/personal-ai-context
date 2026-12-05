import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";

type Props = {
  markdown: string;
  /** Accessible name for the preview region. */
  label?: string;
};

/** Read-only Markdown renderer shared by Skills preview and file preview. */
export function MarkdownViewer({ markdown, label = "Markdown preview" }: Props) {
  return (
    <div className="markdownViewer" role="region" aria-label={label}>
      <ReactMarkdown remarkPlugins={[remarkGfm]}>{markdown}</ReactMarkdown>
    </div>
  );
}
