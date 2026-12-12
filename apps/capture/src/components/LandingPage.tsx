import { useEffect, useState } from "react";
import windowShot from "../assets/paiku-window.png";

const INSTALL_LATEST =
  "curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku.sh | bash";

const RELEASES_URL = "https://github.com/RecursiveTrail/paiku-app/releases";
const COFFEE_URL = "https://buymeacoffee.com/recursivetrail";

const BUNDLED_SKILLS = [
  ["p-ceo", "Set direction and write requirements"],
  ["p-grill", "Ask until the work is clear"],
  ["p-pm", "Drive a slice until it passes"],
  ["p-dev", "Implement what the requirements say"],
  ["p-qa", "Check the result against the requirements"],
  ["p-helper", "Save and look up notes in the pack"],
  ["p-writing-skill", "Write or edit a skill"],
  ["p-feature-skill", "Start a skill that keeps research and decisions for one feature"],
] as const;

export function LandingPage({
  colorMode,
  onToggleColorMode,
}: {
  colorMode: "light" | "dark";
  onToggleColorMode: () => void;
}) {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1600);
    return () => window.clearTimeout(timer);
  }, [copied]);

  useEffect(() => {
    const id = "bmc-cookie-font";
    if (document.getElementById(id)) return;
    const link = document.createElement("link");
    link.id = id;
    link.rel = "stylesheet";
    link.href = "https://fonts.googleapis.com/css?family=Cookie&display=swap";
    document.head.append(link);
  }, []);

  async function copyInstall() {
    try {
      await navigator.clipboard.writeText(INSTALL_LATEST);
      setCopied(true);
      return;
    } catch {
      // The clipboard API can refuse when the page is unfocused. Fall back.
    }
    const area = document.createElement("textarea");
    area.value = INSTALL_LATEST;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.left = "-9999px";
    document.body.append(area);
    area.select();
    const ok = document.execCommand("copy");
    area.remove();
    setCopied(ok);
  }

  return (
    <div className="landing">
      <div className="landingBackdrop">
        <img
          src={windowShot}
          alt="Paiku window with a folder, a Markdown note, and a terminal"
        />
      </div>
      <header className="landingBar">
        <div className="landingFrame">
          <a className="landingBrand" href="#/">
            Paiku
          </a>
          <button
            type="button"
            className="themeSwitch"
            role="switch"
            aria-label="Dark mode"
            aria-checked={colorMode === "dark"}
            onClick={onToggleColorMode}
          >
            <span className="themeSwitchThumb" />
          </button>
        </div>
      </header>

      <div className="landingIntro">
        <h1>Paiku</h1>
        <p className="landingLede">
          A light native desk for Claude Code, Cursor, and the terminal. Paiku stays small
          while those agents run, and keeps the notes and instructions they should already
          know in a folder on your machine (default <code>~/Paiku</code>). No account. The
          folder stays yours.
        </p>
      </div>

      <article className="landingCopy">
          <section aria-labelledby="install-heading">
            <h2 id="install-heading">Install</h2>
            <p>One command installs the latest macOS build. A native app, ready to sit beside the agents you already run.</p>
            <div className="landingInstall">
              <pre>
                <code>{INSTALL_LATEST}</code>
              </pre>
              <button
                type="button"
                className="landingCopyBtn"
                aria-label="Copy install command"
                onClick={() => void copyInstall()}
              >
                {copied ? "Copied" : "Copy"}
              </button>
            </div>
            <p>
              To install a specific version, open the{" "}
              <a href={RELEASES_URL}>releases page</a>.
            </p>
          </section>

          <section aria-labelledby="light-heading">
            <h2 id="light-heading">Light on purpose</h2>
            <p>
              Paiku is a native Mac app: a real window, a real file tree, and a real terminal.
              It stays light while Claude Code, Cursor, or another agent does the heavy work
              right beside your files.
            </p>
          </section>

          <section aria-labelledby="shelves-heading">
            <h2 id="shelves-heading">Shelves</h2>
            <p>
              Give every agent the same memory. A shelf is a topic you want them to remember:
              how you like to work, routines, goals, work, and personal life.
            </p>
            <p>
              Each note is a Markdown file in <code>shelves/&lt;shelf&gt;/</code> inside the pack
              folder. Paiku reads that folder. The usual shelves are <code>preferences</code>,{" "}
              <code>routines</code>, <code>ai-collaboration</code>, <code>goals</code>,{" "}
              <code>work</code>, and <code>personal</code>. Add your own. Every agent sees the
              same files.
            </p>
          </section>

          <section aria-labelledby="skills-heading">
            <h2 id="skills-heading">Skills</h2>
            <p>
              A skill is one job, written once as Markdown at{" "}
              <code>skills/&lt;slug&gt;/SKILL.md</code>. Paiku links that folder into Claude,
              Cursor, and the other agents it already connects, so they can follow the file.
              Edit it in the pack. The link still points at it.
            </p>
          </section>

          <section aria-labelledby="bundled-heading">
            <h2 id="bundled-heading">Bundled skills</h2>
            <p>These come with Paiku, seeded once. Change them or delete them. They stay yours.</p>
            <ul className="landingSkills">
              {BUNDLED_SKILLS.map(([slug, line]) => (
                <li key={slug}>
                  <code>{slug}</code>
                  <span>{line}</span>
                </li>
              ))}
            </ul>
          </section>

          <section aria-labelledby="mcp-heading">
            <h2 id="mcp-heading">MCP server</h2>
            <p>
              When an agent should search and update those notes itself, Paiku includes the
              Personal OS MCP server (<code>personal-os-mcp</code>). The Connect screen has the
              setup prompt. Agents can also read the pack folder on disk and leave MCP off.
            </p>
          </section>

          <p className="landingCoffee">
            <a
              className="landingBmc"
              href={COFFEE_URL}
              target="_blank"
              rel="noopener noreferrer"
            >
              <span className="landingBmcMark" aria-hidden="true">
                ☕
              </span>
              Buy me a coffee
            </a>
          </p>
        </article>
    </div>
  );
}
