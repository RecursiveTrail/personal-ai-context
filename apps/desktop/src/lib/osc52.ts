/** OSC 52 clipboard request from a program in the terminal. */
export type Osc52 =
  | { op: "read" }
  | { op: "write"; text: string };

export function encodeOsc52Text(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i]!);
  return btoa(binary);
}

export function decodeOsc52Text(payload: string): string {
  const binary = atob(payload.replace(/\s/g, ""));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return new TextDecoder().decode(bytes);
}

/** Reply a program reads back after it queries the clipboard. */
export function osc52Reply(text: string): string {
  return `\x1b]52;c;${encodeOsc52Text(text)}\x1b\\`;
}

/** `data` is the OSC 52 payload after the identifier (`c;...` or `c;?`). */
export function parseOsc52(data: string): Osc52 | null {
  const semi = data.indexOf(";");
  if (semi < 0) return null;
  const payload = data.slice(semi + 1);
  if (payload === "?") return { op: "read" };
  if (payload === "") return { op: "write", text: "" };
  try {
    return { op: "write", text: decodeOsc52Text(payload) };
  } catch {
    return null;
  }
}
