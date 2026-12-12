export type DeskRoute =
  | { view: "landing" }
  | { view: "hub" }
  | { view: "ledger" }
  | { view: "audio" }
  | { view: "install" }
  | { view: "guide" }
  | { view: "shelf"; slug: string };

const LANDING_SECTIONS = new Set(["#top", "#install", "#shelves", "#skills", "#mcp"]);

export function parseRoute(hash: string): DeskRoute {
  if (hash === "" || hash === "#" || hash === "#/" || LANDING_SECTIONS.has(hash)) {
    return { view: "landing" };
  }
  if (hash === "#capture") return { view: "hub" };
  if (hash === "#/ledger") return { view: "ledger" };
  if (hash === "#/audio") return { view: "audio" };
  if (hash === "#/install") return { view: "install" };
  if (hash === "#/guide") return { view: "guide" };
  const match = /^#\/shelf\/([^/?#]+)/.exec(hash);
  if (!match?.[1]) return { view: "hub" };
  try {
    return { view: "shelf", slug: decodeURIComponent(match[1]) };
  } catch {
    return { view: "hub" };
  }
}

export function shelfHash(slug: string): string {
  return `#/shelf/${encodeURIComponent(slug)}`;
}
