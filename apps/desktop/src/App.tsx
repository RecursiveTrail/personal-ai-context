import { useEffect, useState } from "react";
import { NavLink, Route, Routes, useLocation } from "react-router-dom";
import { ConnectMcp } from "./components/ConnectMcp";
import { Desk } from "./components/Desk";
import { TerminalPage } from "./components/TerminalPage";
import { listenTerminalViewPrefs } from "./lib/terminalEvents";
import { getTerminalPrefs } from "./lib/tauriApi";

const navClass = ({ isActive }: { isActive: boolean }) => (isActive ? "isActive" : "");

export function App() {
  const { pathname } = useLocation();
  const onTerminal = pathname === "/terminal";
  const [showAppHeader, setShowAppHeader] = useState(true);

  // Header visibility is a persisted View-menu pref; default to shown until it loads.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    getTerminalPrefs()
      .then((prefs) => {
        if (!disposed && prefs.view) setShowAppHeader(prefs.view.showAppHeader);
      })
      .catch(() => {});
    void listenTerminalViewPrefs((view) => setShowAppHeader(view.showAppHeader)).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return (
    <div className="app-shell">
      {showAppHeader && (
        <header className="topbar">
          <nav className="deskNav" aria-label="Desk">
            <NavLink to="/" end className={navClass}>
              Home
            </NavLink>
            <NavLink to="/connect" className={navClass}>
              Connect MCP
            </NavLink>
            <NavLink to="/terminal" className={navClass}>
              Terminal
            </NavLink>
          </nav>
        </header>
      )}
      <div className={onTerminal ? "pageHost" : "pageHost isVisible"}>
        <Routes>
          <Route path="/" element={<Desk />} />
          <Route path="/connect" element={<ConnectMcp />} />
          <Route path="/terminal" element={null} />
        </Routes>
      </div>
      <div className={onTerminal ? "terminalHost isVisible" : "terminalHost"} aria-hidden={!onTerminal}>
        <TerminalPage visible={onTerminal} />
      </div>
    </div>
  );
}
