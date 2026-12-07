import { useEffect, useRef, useState } from "react";
import { Navigate, NavLink, Route, Routes, useLocation, useNavigate } from "react-router-dom";
import { ConnectMcp } from "./components/ConnectMcp";
import { Desk } from "./components/Desk";
import { SkillsPage } from "./components/SkillsPage";
import { TerminalPage, type RestartSnapshot } from "./components/TerminalPage";
import { UpdateBanner } from "./components/UpdateBanner";
import { UpdateDialog } from "./components/UpdateDialog";
import { takeRestartStateOnce } from "./lib/restartStateLatch";
import {
  checkForUpdates,
  openUpdateUi,
  pickWorkspaceFolder,
  setTerminalRouteActive,
  type RestartState,
  type UpdateCheckResult,
} from "./lib/tauriApi";
import { listenUpdaterOpen } from "./lib/updaterEvents";
import { listen } from "@tauri-apps/api/event";

const navClass = ({ isActive }: { isActive: boolean }) => (isActive ? "isActive" : "");

type BannerInfo = { current: string; latest: string };

export function App() {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const onTerminal = pathname === "/terminal";
  const [nativeTerminal, setNativeTerminal] = useState(false);
  const [headerLeading, setHeaderLeading] = useState<HTMLDivElement | null>(null);
  const [updateOpen, setUpdateOpen] = useState(false);
  const [banner, setBanner] = useState<BannerInfo | null>(null);
  const [bannerDismissed, setBannerDismissed] = useState(false);
  const [restartBootstrap, setRestartBootstrap] = useState<RestartSnapshot | null | undefined>(
    undefined,
  );
  const terminalSnapshotRef = useRef<RestartSnapshot>({ terminals: [], activeIndex: 0 });
  const launchCheckStarted = useRef(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    // Desk/Skills/MCP: React dialog. Terminal workbench opens native Update screen in Rust.
    void listenUpdaterOpen(() => setUpdateOpen(true)).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    // Never obscure/hide the native workbench for Update — Ghostty stays up.
    void setTerminalRouteActive(onTerminal, false)
      .then((native) => {
        if (!cancelled) setNativeTerminal(native);
      })
      .catch(() => {
        if (!cancelled) setNativeTerminal(false);
      });
    return () => {
      cancelled = true;
    };
  }, [onTerminal]);

  useEffect(() => {
    let unlistenNav: (() => void) | undefined;
    let unlistenFolder: (() => void) | undefined;
    let unlistenSnap: (() => void) | undefined;
    void listen<string>("paiku://navigate", (ev) => {
      if (typeof ev.payload === "string" && ev.payload.startsWith("/")) {
        navigate(ev.payload);
      }
    }).then((fn) => {
      unlistenNav = fn;
    });
    void listen("paiku://workbench-open-folder", () => {
      void pickWorkspaceFolder();
    }).then((fn) => {
      unlistenFolder = fn;
    });
    void listen<{
      terminals: { id: string; title: string }[];
      activeIndex: number;
    }>("paiku://terminal-restart-snapshot", (ev) => {
      const terminals = (ev.payload?.terminals ?? []).map((t) => ({
        title: t.title || "Terminal",
        cwd: null as string | null,
      }));
      terminalSnapshotRef.current = {
        terminals,
        activeIndex: ev.payload?.activeIndex ?? 0,
      };
    }).then((fn) => {
      unlistenSnap = fn;
    });
    return () => {
      unlistenNav?.();
      unlistenFolder?.();
      unlistenSnap?.();
    };
  }, [navigate]);

  useEffect(() => {
    if (launchCheckStarted.current) return;
    launchCheckStarted.current = true;
    void checkForUpdates()
      .then((result: UpdateCheckResult) => {
        if (result.status === "available" || result.status === "unsupported") {
          setBanner({ current: result.current, latest: result.latest });
        }
      })
      .catch(() => {
        /* silent on launch */
      });
  }, []);

  useEffect(() => {
    let active = true;
    void takeRestartStateOnce()
      .then((state) => {
        if (!active) return;
        if (!state || state.version !== 1) {
          // Do not wipe a bootstrap already applied on this mount.
          setRestartBootstrap((prev) => (prev === undefined ? null : prev));
          return;
        }
        setRestartBootstrap({
          terminals: state.terminals,
          activeIndex: state.activeIndex,
        });
        if (state.route) navigate(state.route, { replace: true });
      })
      .catch(() => {
        if (!active) return;
        setRestartBootstrap((prev) => (prev === undefined ? null : prev));
      });
    return () => {
      active = false;
    };
  }, [navigate]);

  const getRestartState = (): RestartState => ({
    version: 1,
    route: pathname || "/",
    terminals: terminalSnapshotRef.current.terminals,
    activeIndex: terminalSnapshotRef.current.activeIndex,
    savedAt: new Date().toISOString(),
  });

  const showBanner = banner != null && !bannerDismissed;

  return (
    <div className="app-shell">
      {showBanner ? (
        <UpdateBanner
          current={banner.current}
          latest={banner.latest}
          onView={() => {
            if (nativeTerminal) void openUpdateUi();
            else setUpdateOpen(true);
          }}
          onDismiss={() => setBannerDismissed(true)}
        />
      ) : null}
      <header className="topbar">
        <div className="topbarInner">
          <div
            className="topbarLeading"
            ref={setHeaderLeading}
            data-testid="app-header-leading"
            aria-hidden={!onTerminal}
          />
          <nav className="deskNav" aria-label="Desk">
            <NavLink to="/terminal" className={navClass}>
              Terminal
            </NavLink>
            <NavLink to="/shelves" className={navClass}>
              Shelves
            </NavLink>
            <NavLink to="/skills" className={navClass}>
              Skills
            </NavLink>
            <NavLink to="/connect" className={navClass}>
              MCP
            </NavLink>
          </nav>
        </div>
      </header>
      <div className={onTerminal ? "pageHost" : "pageHost isVisible"}>
        <Routes>
          <Route path="/" element={<Navigate to="/terminal" replace />} />
          <Route path="/shelves" element={<Desk />} />
          <Route path="/skills" element={<SkillsPage />} />
          <Route path="/connect" element={<ConnectMcp />} />
          <Route path="/terminal" element={null} />
        </Routes>
      </div>
      {!nativeTerminal ? (
        <div
          className={onTerminal ? "terminalHost isVisible" : "terminalHost"}
          aria-hidden={!onTerminal}
        >
          <TerminalPage
            visible={onTerminal}
            chromeObscured={updateOpen}
            headerSlot={headerLeading}
            allowBootstrap={restartBootstrap !== undefined}
            restartBootstrap={restartBootstrap ?? null}
            onRestartSnapshot={(snap) => {
              terminalSnapshotRef.current = snap;
            }}
          />
        </div>
      ) : null}
      <UpdateDialog
        open={updateOpen}
        onClose={() => setUpdateOpen(false)}
        getRestartState={getRestartState}
      />
    </div>
  );
}
