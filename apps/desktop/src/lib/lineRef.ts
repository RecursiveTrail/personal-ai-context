export function formatLineRef(path: string, startLine: number, endLine: number): string {
  const p = path.replace(/\\/g, "/");
  const a = Math.min(startLine, endLine);
  const b = Math.max(startLine, endLine);
  return a === b ? `${p}:${a}` : `${p}:${a}-${b}`;
}

export function lineRangeFromSelection(
  root: ParentNode,
  selection: Selection | null,
): { start: number; end: number } | null {
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return null;
  const range = selection.getRangeAt(0);
  if (!root.contains(range.commonAncestorContainer)) return null;
  const lines = Array.from(root.querySelectorAll(".fileCodeLine"));
  if (lines.length === 0) return null;
  const startNode =
    range.startContainer.nodeType === Node.ELEMENT_NODE
      ? (range.startContainer as Element)
      : range.startContainer.parentElement;
  const endNode =
    range.endContainer.nodeType === Node.ELEMENT_NODE
      ? (range.endContainer as Element)
      : range.endContainer.parentElement;
  if (!startNode || !endNode) return null;
  const startEl = startNode.closest(".fileCodeLine");
  const endEl = endNode.closest(".fileCodeLine");
  if (!startEl || !endEl) return null;
  const start = lines.indexOf(startEl) + 1;
  const end = lines.indexOf(endEl) + 1;
  if (start < 1 || end < 1) return null;
  return { start: Math.min(start, end), end: Math.max(start, end) };
}
