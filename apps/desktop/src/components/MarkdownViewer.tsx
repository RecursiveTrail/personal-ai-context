import { createElement, type HTMLAttributes, type MouseEvent } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

type Props = {
  markdown: string;
  /** Accessible name for the preview region. */
  label?: string;
  /** `editor` = VS Code–style dark preview (file viewer); `desk` = light Skills UI. */
  variant?: "desk" | "editor";
  onMouseUp?: (event: MouseEvent<HTMLDivElement>) => void;
};

type SourceNode = {
  position?: { start?: { line?: number }; end?: { line?: number } };
};

const SOURCE_LINE_TAGS = [
  "p",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "li",
  "blockquote",
  "pre",
  "code",
  "td",
  "th",
] as const;

function withSourceLine(tag: (typeof SOURCE_LINE_TAGS)[number]) {
  return function SourceLined({
    node,
    ...props
  }: HTMLAttributes<HTMLElement> & { node?: SourceNode }) {
    const start = node?.position?.start?.line;
    const end = node?.position?.end?.line ?? start;
    return createElement(tag, {
      ...props,
      ...(typeof start === "number"
        ? { "data-source-line": String(start), "data-source-line-end": String(end) }
        : {}),
    });
  };
}

const sourceLineComponents = Object.fromEntries(
  SOURCE_LINE_TAGS.map((tag) => [tag, withSourceLine(tag)]),
) as Components;

/** Read-only Markdown renderer shared by Skills preview and file preview. */
export function MarkdownViewer({
  markdown,
  label = "Markdown preview",
  variant = "desk",
  onMouseUp,
}: Props) {
  return (
    <div
      className={variant === "editor" ? "markdownViewer isEditor" : "markdownViewer"}
      role="region"
      aria-label={label}
      onMouseUp={onMouseUp}
    >
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={sourceLineComponents}>
        {markdown}
      </ReactMarkdown>
    </div>
  );
}
