/** Join a workspace root and a tree-relative path into an absolute OS path. */
export function joinAbsolutePath(root: string, relative: string): string {
  const rel = relative.replace(/\\/g, "/").replace(/^\/+|\/+$/g, "");
  const windows = /^[A-Za-z]:[\\/]/.test(root) || (root.includes("\\") && !root.includes("/"));
  const trimmed = root.replace(/[\\/]+$/, "");
  if (!rel) return trimmed;
  if (windows) return `${trimmed}\\${rel.replace(/\//g, "\\")}`;
  return `${trimmed}/${rel}`;
}
