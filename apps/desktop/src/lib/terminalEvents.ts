import { listen } from "@tauri-apps/api/event";
import type { TerminalPrefs } from "./tauriApi";

export type TerminalDataEvent = { id: string; data: string };
export type TerminalExitEvent = { id: string; code?: number | null };

export const listenTerminalData = (cb: (e: TerminalDataEvent) => void) =>
  listen<TerminalDataEvent>("terminal://data", (event) => cb(event.payload));

export const listenTerminalExit = (cb: (e: TerminalExitEvent) => void) =>
  listen<TerminalExitEvent>("terminal://exit", (event) => cb(event.payload));

export const listenTerminalPrefs = (cb: (prefs: TerminalPrefs) => void) =>
  listen<TerminalPrefs>("terminal://prefs", (event) => cb(event.payload));

export const listenOpenPreferences = (cb: () => void) =>
  listen("terminal://open-preferences", () => cb());

export const listenTerminalClipboardAsk = (cb: (event: { id: string }) => void) =>
  listen<{ id: string }>("terminal://clipboard-ask", (event) => cb(event.payload));
