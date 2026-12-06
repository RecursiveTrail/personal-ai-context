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
  type RestartState,
  type UpdateCheckResult,
} from "./lib/tauriApi";
import { listenUpdaterOpen } from "./lib/updaterEvents";

const navClass = ({ isActive }: { isActive: boolean }) => (isActive ? "isActive" : "");

type BannerInfo = { current: string; latest: string };

export function App() {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const onTerminal = pathname === "/terminal";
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
    void listenUpdaterOpen(() => setUpdateOpen(true)).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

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
          onView={() => setUpdateOpen(true)}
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
      <div className={onTerminal ? "terminalHost isVisible" : "terminalHost"} aria-hidden={!onTerminal}>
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
      <UpdateDialog
        open={updateOpen}
        onClose={() => setUpdateOpen(false)}
        getRestartState={getRestartState}
      />
    </div>
  );
}
