import { takeRestartState, type RestartState } from "./tauriApi";

/** Shared across StrictMode remounts: take_restart_state is load+clear. */
let shared: Promise<RestartState | null> | null = null;

export function takeRestartStateOnce(): Promise<RestartState | null> {
  if (!shared) {
    shared = takeRestartState();
  }
  return shared;
}

/** Test helper — clears the latch between cases. */
export function resetRestartStateLatch(): void {
  shared = null;
}
