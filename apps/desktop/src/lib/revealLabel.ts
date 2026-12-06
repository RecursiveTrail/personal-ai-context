export type OsKind = "macos" | "windows" | "linux";

export function revealLabel(os: OsKind): string {
  switch (os) {
    case "macos":
      return "Reveal in Finder";
    case "windows":
      return "Reveal in File Explorer";
    case "linux":
      return "Open Containing Folder";
  }
}

export function detectOs(): OsKind {
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes("mac")) return "macos";
  if (ua.includes("win")) return "windows";
  return "linux";
}
