import { NavLink, Route, Routes, useLocation, useNavigate } from "react-router-dom";
import { ConnectMcp } from "./components/ConnectMcp";
import { Desk } from "./components/Desk";
import { SkillsPage } from "./components/SkillsPage";
import { TerminalPage } from "./components/TerminalPage";

const navClass = ({ isActive }: { isActive: boolean }) => (isActive ? "isActive" : "");

export function App() {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const onTerminal = pathname === "/terminal";
  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="topbarInner">
          <div className="brand">
            <h1>Chit</h1>
            <p className="tagline">
              The local consciousness layer and MCP runtime for personal AI agents.
            </p>
            <button
              type="button"
              className="brandHome"
              aria-label="Home"
              onClick={() => navigate("/")}
            />
          </div>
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
        <TerminalPage visible={onTerminal} />
      </div>
    </div>
  );
}
