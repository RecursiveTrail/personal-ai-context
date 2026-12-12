const INSTALL_LATEST =
  "curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku.sh | bash";

const RELEASES_URL = "https://github.com/RecursiveTrail/paiku-app/releases";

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
  return (
    <div className="landing">
      <header className="landingBar">
        <a className="landingBrand" href="#/">
          Paiku
        </a>
        <div className="landingBarTools">
          <a className="landingCapture" href="#capture">
            Capture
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

      <div className="landingStage">
        <div className="landingScene" aria-hidden="true">
          <div className="landingPlane landingPlaneA">shelves/</div>
          <div className="landingPlane landingPlaneB">skills/</div>
          <div className="landingPlane landingPlaneC">mcp</div>
        </div>

        <article className="landingCopy">
          <h1>Paiku</h1>
          <p className="landingLede">
            Paiku is a local desktop app. Your notes and agent instructions live in a folder on
            your machine (default <code>~/Paiku</code>). You run agents next to that folder. No
            account.
          </p>

          <section aria-labelledby="install-heading">
            <h2 id="install-heading">Install</h2>
            <p>This installs the latest macOS build.</p>
            <pre className="landingInstall">
              <code>{INSTALL_LATEST}</code>
            </pre>
            <p>
              To install a specific version, open the{" "}
              <a href={RELEASES_URL}>releases page</a>.
            </p>
          </section>

          <section aria-labelledby="shelves-heading">
            <h2 id="shelves-heading">Shelves</h2>
            <p>
              A shelf is a topic you want agents to remember: how you like to work, routines,
              goals, work, and personal life.
            </p>
            <p>
              Each note is a Markdown file in <code>shelves/&lt;shelf&gt;/</code> inside the pack
              folder. Paiku reads that folder. The usual shelves are <code>preferences</code>,{" "}
              <code>routines</code>, <code>ai-collaboration</code>, <code>goals</code>,{" "}
              <code>work</code>, and <code>personal</code>. You can add your own. Agents see those
              same files.
            </p>
          </section>

          <section aria-labelledby="skills-heading">
            <h2 id="skills-heading">Skills</h2>
            <p>
              A skill is one job, written as Markdown at <code>skills/&lt;slug&gt;/SKILL.md</code>.
              Paiku links each skill folder into the agent skill directories (Claude, Cursor, and
              the other agent folders it already links) so the agent can follow that file. You
              edit the file in the pack; the link still points at it.
            </p>
          </section>

          <section aria-labelledby="bundled-heading">
            <h2 id="bundled-heading">Bundled skills</h2>
            <p>Paiku seeds these once. Your edits and deletes stay yours.</p>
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
              Paiku includes the Personal OS MCP server (<code>personal-os-mcp</code>). It lists,
              searches, reads, and writes the same pack. The app’s Connect screen has the setup
              prompt. Agents can also read the pack folder on disk without turning MCP on.
            </p>
          </section>

          <p className="landingEnd">
            <a href="#capture">Capture</a>
          </p>
        </article>
      </div>
    </div>
  );
}
