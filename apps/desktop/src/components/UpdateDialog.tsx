import { useEffect, useState } from "react";
import {
  checkForUpdates,
  downloadUpdate,
  installAndRestart,
  openReleasePage,
  type DownloadProgress,
  type RestartState,
  type UpdateCheckResult,
} from "../lib/tauriApi";
import { listenDownloadProgress } from "../lib/updaterEvents";

type Props = {
  open: boolean;
  onClose: () => void;
  /** Snapshot of route + terminals for post-install restore. */
  getRestartState: () => RestartState;
};

type Phase =
  | { kind: "checking" }
  | { kind: "result"; result: UpdateCheckResult }
  | { kind: "downloading"; result: Extract<UpdateCheckResult, { status: "available" }>; progress: DownloadProgress | null }
  | {
      kind: "ready";
      result: Extract<UpdateCheckResult, { status: "available" }>;
      dmgPath: string;
    }
  | { kind: "installing" }
  | { kind: "actionError"; message: string; result: UpdateCheckResult | null };

function formatProgress(progress: DownloadProgress | null): string {
  if (!progress) return "Starting download…";
  if (progress.total == null || progress.total === 0) {
    return `Downloaded ${progress.received} bytes…`;
  }
  const pct = Math.min(100, Math.round((progress.received / progress.total) * 100));
  return `Downloaded ${progress.received} / ${progress.total} bytes (${pct}%)`;
}

export function UpdateDialog({ open, onClose, getRestartState }: Props) {
  const [phase, setPhase] = useState<Phase>({ kind: "checking" });

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setPhase({ kind: "checking" });
    void checkForUpdates()
      .then((result) => {
        if (!cancelled) setPhase({ kind: "result", result });
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setPhase({
            kind: "result",
            result: {
              status: "error",
              message: error instanceof Error ? error.message : String(error),
            },
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [open]);

  useEffect(() => {
    if (!open || phase.kind !== "downloading") return;
    let unlisten: (() => void) | undefined;
    void listenDownloadProgress((progress) => {
      setPhase((current) =>
        current.kind === "downloading" ? { ...current, progress } : current,
      );
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [open, phase.kind]);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const startDownload = async (result: Extract<UpdateCheckResult, { status: "available" }>) => {
    setPhase({ kind: "downloading", result, progress: null });
    try {
      const { path } = await downloadUpdate(result.assetUrl, result.assetDigest);
      setPhase({ kind: "ready", result, dmgPath: path });
    } catch (error: unknown) {
      setPhase({
        kind: "actionError",
        message: error instanceof Error ? error.message : String(error),
        result,
      });
    }
  };

  const startInstall = async (dmgPath: string) => {
    setPhase({ kind: "installing" });
    try {
      await installAndRestart(dmgPath, getRestartState());
    } catch (error: unknown) {
      setPhase({
        kind: "actionError",
        message: error instanceof Error ? error.message : String(error),
        result: null,
      });
    }
  };

  const body = (() => {
    if (phase.kind === "checking") {
      return <p className="modalCopy">Checking for updates…</p>;
    }
    if (phase.kind === "downloading") {
      return (
        <>
          <p className="modalCopy">Downloading {phase.result.latest}…</p>
          <p className="modalCopy" data-testid="download-progress">
            {formatProgress(phase.progress)}
          </p>
        </>
      );
    }
    if (phase.kind === "installing") {
      return <p className="modalCopy">Installing and restarting…</p>;
    }
    if (phase.kind === "ready") {
      return (
        <>
          <p className="modalCopy">
            Version {phase.result.latest} is ready to install. Chit will restart after install.
          </p>
          <div className="modalActions">
            <button type="button" onClick={onClose}>
              Close
            </button>
            <button type="button" className="primary" onClick={() => void startInstall(phase.dmgPath)}>
              Install &amp; Restart
            </button>
          </div>
        </>
      );
    }
    if (phase.kind === "actionError") {
      return (
        <>
          <p className="modalCopy" role="alert">
            {phase.message}
          </p>
          <div className="modalActions">
            <button type="button" onClick={onClose}>
              Close
            </button>
            {phase.result?.status === "available" ? (
              <button
                type="button"
                className="primary"
                onClick={() => {
                  if (phase.result?.status === "available") void startDownload(phase.result);
                }}
              >
                Retry download
              </button>
            ) : null}
          </div>
        </>
      );
    }

    const { result } = phase;
    if (result.status === "upToDate") {
      return (
        <>
          <p className="modalCopy">You&rsquo;re up to date ({result.current}).</p>
          <div className="modalActions">
            <button type="button" onClick={onClose}>
              Close
            </button>
          </div>
        </>
      );
    }
    if (result.status === "error") {
      return (
        <>
          <p className="modalCopy" role="alert">
            {result.message}
          </p>
          <div className="modalActions">
            <button type="button" onClick={onClose}>
              Close
            </button>
          </div>
        </>
      );
    }
    if (result.status === "unsupported") {
      return (
        <>
          <p className="modalCopy">
            Version {result.latest} is available, but in-app install is not available for this
            platform. Open the release page to download manually.
          </p>
          <div className="modalActions">
            <button type="button" onClick={onClose}>
              Close
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => void openReleasePage(result.releaseUrl)}
            >
              Open release page
            </button>
          </div>
        </>
      );
    }
    return (
      <>
        <p className="modalCopy">
          Update available: {result.latest} (you have {result.current}).
        </p>
        {result.notes ? <p className="modalCopy updateNotes">{result.notes}</p> : null}
        <div className="modalActions">
          <button type="button" onClick={onClose}>
            Close
          </button>
          <button type="button" className="primary" onClick={() => void startDownload(result)}>
            Download
          </button>
        </div>
      </>
    );
  })();

  return (
    <div className="modalBackdrop" onClick={onClose}>
      <div
        className="modal updateDialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="update-dialog-title"
        onClick={(event) => event.stopPropagation()}
      >
        <h2 id="update-dialog-title">Check for Updates</h2>
        {body}
      </div>
    </div>
  );
}
