import { listen } from "@tauri-apps/api/event";
import type { DownloadProgress } from "./tauriApi";

export const UPDATER_OPEN_EVENT = "updater://open";
export const UPDATER_AVAILABLE_EVENT = "updater://available";
export const UPDATER_DOWNLOAD_PROGRESS_EVENT = "updater://download-progress";

export const listenUpdaterOpen = (cb: () => void) =>
  listen(UPDATER_OPEN_EVENT, () => cb());

export const listenDownloadProgress = (cb: (progress: DownloadProgress) => void) =>
  listen<DownloadProgress>(UPDATER_DOWNLOAD_PROGRESS_EVENT, (event) => cb(event.payload));
