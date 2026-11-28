import { listen } from "@tauri-apps/api/event";

export type TerminalDataEvent = { id: string; data: string };
export type TerminalExitEvent = { id: string; code?: number | null };

export const listenTerminalData = (cb: (e: TerminalDataEvent) => void) =>
  listen<TerminalDataEvent>("terminal://data", (event) => cb(event.payload));

export const listenTerminalExit = (cb: (e: TerminalExitEvent) => void) =>
  listen<TerminalExitEvent>("terminal://exit", (event) => cb(event.payload));
