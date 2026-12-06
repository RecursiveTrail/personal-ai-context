import { useEffect, useState } from "react";
import { NavLink, Route, Routes, useLocation } from "react-router-dom";
import { ConnectMcp } from "./components/ConnectMcp";
import { Desk } from "./components/Desk";
import { SkillsPage } from "./components/SkillsPage";
import { TerminalPage } from "./components/TerminalPage";
import { UpdateDialog } from "./components/UpdateDialog";
import type { RestartState } from "./lib/tauriApi";
import { listenUpdaterOpen } from "./lib/updaterEvents";

const navClass = ({ isActive }: { isActive: boolean }) => (isActive ? "isActive" : "");

export function App() {
  const { pathname } = useLocation();
  const onTerminal = pathname === "/terminal";
  const [headerLeading, setHeaderLeading] = useState<HTMLDivElement | null>(null);
  const [updateOpen, setUpdateOpen] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listenUpdaterOpen(() => setUpdateOpen(true)).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  const getRestartState = (): RestartState => ({
    version: 1,
    route: pathname || "/",
    // Task 6 fills live terminal tabs; stub empty until then.
    terminals: [],
    activeIndex: 0,
    savedAt: new Date().toISOString(),
  });

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="topbarInner">
          <div
            className="topbarLeading"
            ref={setHeaderLeading}
            data-testid="app-header-leading"
            aria-hidden={!onTerminal}
          />
          <nav className="deskNav" aria-label="Desk">
            <NavLink to="/" end className={navClass}>
              Home
            </NavLink>
            <NavLink to="/skills" className={navClass}>
              Skills
            </NavLink>
            <NavLink to="/connect" className={navClass}>
              Connect MCP
            </NavLink>
            <NavLink to="/terminal" className={navClass}>
              Terminal
            </NavLink>
          </nav>
        </div>
      </header>
      <div className={onTerminal ? "pageHost" : "pageHost isVisible"}>
        <Routes>
          <Route path="/" element={<Desk />} />
          <Route path="/skills" element={<SkillsPage />} />
          <Route path="/connect" element={<ConnectMcp />} />
          <Route path="/terminal" element={null} />
        </Routes>
      </div>
      <div className={onTerminal ? "terminalHost isVisible" : "terminalHost"} aria-hidden={!onTerminal}>
        <TerminalPage visible={onTerminal} headerSlot={headerLeading} />
      </div>
      <UpdateDialog
        open={updateOpen}
        onClose={() => setUpdateOpen(false)}
        getRestartState={getRestartState}
      />
    </div>
  );
}
