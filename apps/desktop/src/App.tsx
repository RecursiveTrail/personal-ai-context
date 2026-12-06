import { useState } from "react";
import { Navigate, NavLink, Route, Routes, useLocation } from "react-router-dom";
import { ConnectMcp } from "./components/ConnectMcp";
import { Desk } from "./components/Desk";
import { SkillsPage } from "./components/SkillsPage";
import { TerminalPage } from "./components/TerminalPage";

const navClass = ({ isActive }: { isActive: boolean }) => (isActive ? "isActive" : "");

export function App() {
  const { pathname } = useLocation();
  const onTerminal = pathname === "/terminal";
  const [headerLeading, setHeaderLeading] = useState<HTMLDivElement | null>(null);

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
              Connect MCP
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
        <TerminalPage visible={onTerminal} headerSlot={headerLeading} />
      </div>
    </div>
  );
}
