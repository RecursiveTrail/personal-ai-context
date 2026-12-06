import { useEffect, useRef, useState } from "react";
import {
  cancelDownload,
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

type AvailableResult = Extract<UpdateCheckResult, { status: "available" }>;

type Phase =
  | { kind: "checking" }
  | { kind: "result"; result: UpdateCheckResult }
  | { kind: "downloading"; result: AvailableResult; progress: DownloadProgress | null }
  | {
      kind: "ready";
      result: AvailableResult;
      dmgPath: string;
      installError?: string;
    }
  | { kind: "installing"; result: AvailableResult; dmgPath: string }
  | { kind: "actionError"; message: string; result: UpdateCheckResult | null };

function formatProgress(progress: DownloadProgress | null): string {
  if (!progress) return "Starting download…";
  if (progress.total == null || progress.total === 0) {
    return `Downloaded ${progress.received} bytes…`;
  }
  const pct = Math.min(100, Math.round((progress.received / progress.total) * 100));
  return `Downloaded ${progress.received} / ${progress.total} bytes (${pct}%)`;
}

function isCancelError(error: unknown): boolean {
  const message = error instanceof Error ? error.message : String(error);
  return /cancel/i.test(message);
}

export function UpdateDialog({ open, onClose, getRestartState }: Props) {
  const [phase, setPhase] = useState<Phase>({ kind: "checking" });
  const sessionRef = useRef(0);
  const phaseRef = useRef(phase);
  phaseRef.current = phase;

  useEffect(() => {
    if (!open) return;
    const session = ++sessionRef.current;
    setPhase({ kind: "checking" });
    void checkForUpdates()
      .then((result) => {
        if (session === sessionRef.current) setPhase({ kind: "result", result });
      })
      .catch((error: unknown) => {
        if (session === sessionRef.current) {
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
      if (phaseRef.current.kind === "downloading") {
        sessionRef.current += 1;
        void cancelDownload().catch(() => {});
      }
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

  const cancelDownloadAndClose = async () => {
    sessionRef.current += 1;
    try {
      await cancelDownload();
    } catch {
      // Best-effort abort; still close the dialog.
    }
    onClose();
  };

  const requestDismiss = () => {
    if (phaseRef.current.kind === "downloading") {
      void cancelDownloadAndClose();
      return;
    }
    if (phaseRef.current.kind === "installing") return;
    onClose();
  };

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") requestDismiss();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const startDownload = async (result: AvailableResult) => {
    const session = sessionRef.current;
    setPhase({ kind: "downloading", result, progress: null });
    try {
      const { path } = await downloadUpdate(result.assetUrl, result.assetDigest);
      if (session !== sessionRef.current) return;
      setPhase({ kind: "ready", result, dmgPath: path });
    } catch (error: unknown) {
      if (session !== sessionRef.current || isCancelError(error)) return;
      setPhase({
        kind: "actionError",
        message: error instanceof Error ? error.message : String(error),
        result,
      });
    }
  };

  const startInstall = async (result: AvailableResult, dmgPath: string) => {
    setPhase({ kind: "installing", result, dmgPath });
    try {
      await installAndRestart(dmgPath, getRestartState());
    } catch (error: unknown) {
      setPhase({
        kind: "ready",
        result,
        dmgPath,
        installError: error instanceof Error ? error.message : String(error),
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
          <div className="modalActions">
            <button type="button" onClick={() => void cancelDownloadAndClose()}>
              Cancel
            </button>
          </div>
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
            Version {phase.result.latest} is ready to install. Paiku will restart after install.
          </p>
          {phase.installError ? (
            <p className="modalCopy" role="alert">
              {phase.installError}
            </p>
          ) : null}
          <div className="modalActions">
            <button type="button" onClick={onClose}>
              Close
            </button>
            <button
              type="button"
              className="primary"
              onClick={() => void startInstall(phase.result, phase.dmgPath)}
            >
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
            Version {result.latest} is available. In-app install is only supported on macOS — open
            the release page to download and install manually.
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
    <div className="modalBackdrop" onClick={requestDismiss}>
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
