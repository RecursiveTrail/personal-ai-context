import { useEffect, useState } from "react";
import windowShot from "../assets/paiku-window.png";

const INSTALL_LATEST =
  "curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku.sh | bash";

const RELEASES_URL = "https://github.com/RecursiveTrail/paiku-app/releases";
const COFFEE_URL = "https://buymeacoffee.com/recursivetrail";

const BUNDLED_SKILLS = [
  ["p-ceo", "Takes the requirement, runs p-grill until it is solid, then splits it into features"],
  ["p-grill", "Asks until the goal, the limits, and done-when are solid"],
  ["p-pm", "Leads one feature: p-dev builds it and p-qa checks it, until that check passes"],
  ["p-dev", "Builds the feature the requirements describe"],
  ["p-qa", "Checks the feature against the requirements and blocks a false done"],
  ["p-helper", "Saves research and the notes the team should remember"],
  ["p-writing-skill", "Writes or edits a skill"],
  ["p-feature-skill", "Keeps research and decisions for one feature"],
] as const;

const SHELVES = [
  {
    id: "preferences",
    icon: "tune",
    desc: "Stores your coding style, editor habits, naming conventions, and formatting rules so you never repeat them in a fresh prompt.",
    files: "code-style.md · git-commits.md · review-checklist.md",
  },
  {
    id: "routines",
    icon: "repeat",
    desc: "Captures recurring workflows like morning triage, release checklists, and end-of-day handoffs that agents can run on cue.",
    files: "morning-triage.md · release-day.md · weekly-review.md",
  },
  {
    id: "ai-collaboration",
    icon: "hub",
    desc: "Defines boundaries and collaboration norms for Claude Code, Cursor, and terminal agents working in your repositories.",
    files: "guardrails.md · test-policy.md · handoff-format.md",
  },
  {
    id: "goals",
    icon: "flag",
    desc: "Keeps current milestones and active priorities visible so every agent aligns suggestions with what you are actually shipping.",
    files: "q4-roadmap.md · launch-targets.md",
  },
  {
    id: "work",
    icon: "work_outline",
    desc: "Holds architecture notes, service maps, and team decisions in plain Markdown right beside your active codebases.",
    files: "architecture.md · deploy-notes.md · incidents.md",
  },
  {
    id: "personal",
    icon: "person_outline",
    desc: "Private local notes for side projects, reading lists, and personal reminders, stored only on your machine.",
    files: "side-projects.md · reading-list.md",
  },
] as const;

const PROJECT_FILES = [
  {
    id: "readme",
    label: "README.md",
    icon: "description",
    path: "my-app/README.md",
    lines: [
      "# my-app",
      "The folder you opened in Terminal.",
      "Markdown opens in the preview beside the shell.",
      "Notes and skills stay in ~/Paiku, not in this repo.",
    ],
  },
  {
    id: "notes",
    label: "docs/notes.md",
    icon: "description",
    path: "my-app/docs/notes.md",
    lines: [
      "# Notes",
      "A project file the agent can read because it is in this folder.",
      "Your lasting instructions live in ~/Paiku/shelves.",
    ],
  },
  {
    id: "main",
    label: "src/main.ts",
    icon: "code",
    path: "my-app/src/main.ts",
    lines: ["export function main() {", "  // Claude or Codex runs in the terminal next to this file.", "}"],
  },
] as const;

const SHELF_FILES = [
  {
    id: "preferences",
    label: "preferences/how-i-work.md",
    icon: "description",
    path: "~/Paiku/shelves/preferences/how-i-work.md",
    lines: [
      "# How I work",
      "An example note you write. Paiku does not invent this file.",
      "Every agent that can read ~/Paiku sees the same Markdown.",
    ],
  },
  {
    id: "routines",
    label: "routines/daily.md",
    icon: "description",
    path: "~/Paiku/shelves/routines/daily.md",
    lines: ["# Daily", "Morning review, then the handoff you want agents to follow."],
  },
  {
    id: "goals",
    label: "goals/now.md",
    icon: "description",
    path: "~/Paiku/shelves/goals/now.md",
    lines: ["# Now", "The outcome you are actually shipping."],
  },
] as const;

const SKILL_FILES = [
  {
    id: "p-ceo",
    label: "p-ceo/SKILL.md",
    icon: "bolt",
    path: "~/Paiku/skills/p-ceo/SKILL.md",
    lines: ["# p-ceo", "Set direction and write requirements.", "Paiku links this folder into Claude, Cursor, and Codex."],
  },
  {
    id: "p-dev",
    label: "p-dev/SKILL.md",
    icon: "bolt",
    path: "~/Paiku/skills/p-dev/SKILL.md",
    lines: ["# p-dev", "Implement what the requirements say.", "You edit the file in ~/Paiku. The link still points at it."],
  },
  {
    id: "p-qa",
    label: "p-qa/SKILL.md",
    icon: "bolt",
    path: "~/Paiku/skills/p-qa/SKILL.md",
    lines: ["# p-qa", "Check the result against the requirements."],
  },
] as const;

const AGENTS = [
  {
    id: "claude",
    label: "Claude Code",
    icon: "smart_toy",
    from: "~/.claude/skills/p-dev",
    to: "~/Paiku/skills/p-dev",
  },
  {
    id: "cursor",
    label: "Cursor",
    icon: "code",
    from: "~/.cursor/skills/p-dev",
    to: "~/Paiku/skills/p-dev",
  },
  {
    id: "other",
    label: "Codex",
    icon: "terminal",
    from: "~/.agents/skills/p-dev",
    to: "~/Paiku/skills/p-dev",
  },
] as const;

const TERM_PRESETS = {
  claude: `my-app $ claude
Claude Code is running in this folder.
Linked skill: ~/Paiku/skills/p-dev
Shelves it can read: ~/Paiku/shelves`,
  codex: `my-app $ codex
Codex is running in this folder, beside the open files.
Linked skill: ~/.agents/skills/p-dev -> ~/Paiku/skills/p-dev`,
  links: `~/.claude/skills/p-dev -> ~/Paiku/skills/p-dev
~/.cursor/skills/p-dev -> ~/Paiku/skills/p-dev
~/.agents/skills/p-dev -> ~/Paiku/skills/p-dev`,
} as const;

const DESK_ROUTES = ["terminal", "shelves", "skills", "mcp"] as const;

function Icon({ name }: { name: string }) {
  return (
    <span className="landingIcon" aria-hidden="true">
      {name}
    </span>
  );
}

export function LandingPage({
  colorMode,
  onToggleColorMode,
}: {
  colorMode: "light" | "dark";
  onToggleColorMode: () => void;
}) {
  const [copied, setCopied] = useState(false);
  const [preview, setPreview] = useState<"shot" | "live">("shot");
  const [deskRoute, setDeskRoute] = useState<(typeof DESK_ROUTES)[number]>("terminal");
  const [fileId, setFileId] = useState("readme");
  const [termId, setTermId] = useState<keyof typeof TERM_PRESETS>("claude");
  const [agentId, setAgentId] = useState<(typeof AGENTS)[number]["id"]>("claude");
  const [shelfId, setShelfId] = useState<(typeof SHELVES)[number]["id"]>("preferences");
  const [mcpOn, setMcpOn] = useState(true);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1600);
    return () => window.clearTimeout(timer);
  }, [copied]);

  useEffect(() => {
    const id = "landing-fonts";
    if (document.getElementById(id)) return;
    const link = document.createElement("link");
    link.id = id;
    link.rel = "stylesheet";
    link.href =
      "https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=JetBrains+Mono:wght@400;500&family=Space+Grotesk:wght@600;700&family=Material+Symbols+Outlined:opsz,wght,FILL,GRAD@24,500,0,0&display=swap";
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

  const deskFiles =
    deskRoute === "shelves" ? SHELF_FILES : deskRoute === "skills" ? SKILL_FILES : PROJECT_FILES;
  const file = deskFiles.find((item) => item.id === fileId) ?? deskFiles[0];
  const agent = AGENTS.find((item) => item.id === agentId) ?? AGENTS[0];
  const shelf = SHELVES.find((item) => item.id === shelfId) ?? SHELVES[0];

  return (
    <div className="landing">
      <header className="landingBar">
        <div className="landingFrame">
          <a className="landingBrand" href="#top">
            <span className="landingMark">
              <Icon name="dock_to_left" />
            </span>
            Paiku
          </a>
          <nav className="landingNav" aria-label="Primary">
            <a href="#install">Install</a>
            <a href="#shelves">Shelves</a>
            <a href="#skills">Skills</a>
            <a href="#mcp">MCP</a>
          </nav>
          <div className="landingActions">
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
            <a className="landingGhost" href={RELEASES_URL} target="_blank" rel="noopener noreferrer">
              Releases
              <Icon name="arrow_outward" />
            </a>
            <a className="landingCoffeeNav" href={COFFEE_URL} target="_blank" rel="noopener noreferrer">
              <Icon name="local_cafe" />
              Buy me a coffee
            </a>
          </div>
        </div>
      </header>

      <main id="top">
        <section id="install" className="landingHero">
          <div className="landingWrap landingHeroInner">
            <p className="landingPill">
              <span className="landingPillDot" aria-hidden="true" />
              Native macOS · Local ~/Paiku folder · No account
            </p>
            <div className="landingHeadline">
              <h1>
                A light native desk with a built-in terminal for Claude Code, Cursor, and the
                agents you already run.
              </h1>
              <p>
                Paiku stays small while those agents run, and keeps the notes and instructions
                they should already know in a folder on your machine (<code>~/Paiku</code>). No
                account. The folder stays yours.
              </p>
            </div>

            <div className="landingInstallBlock">
              <div className="landingInstall">
                <pre>
                  <span className="landingPrompt" aria-hidden="true">
                    $
                  </span>
                  <code>{INSTALL_LATEST}</code>
                </pre>
                <button
                  type="button"
                  className="landingCopyBtn"
                  aria-label="Copy install command"
                  onClick={() => void copyInstall()}
                >
                  <Icon name={copied ? "check" : "content_copy"} />
                  <span className="landingCopyLabel">{copied ? "Copied" : "Copy"}</span>
                </button>
              </div>
              <p className="landingInstallNote">
                One command installs the latest macOS build. To install a specific version, open
                the{" "}
                <a href={RELEASES_URL} target="_blank" rel="noopener noreferrer">
                  releases page
                </a>
                .
              </p>
            </div>

            <div className="landingStage">
              <div className="landingTabs" role="tablist" aria-label="App preview mode">
                <button
                  type="button"
                  role="tab"
                  aria-selected={preview === "shot"}
                  onClick={() => setPreview("shot")}
                >
                  <Icon name="screenshot_monitor" />
                  App Screenshot
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={preview === "live"}
                  onClick={() => setPreview("live")}
                >
                  <Icon name="interactive_space" />
                  Interactive Desk
                </button>
              </div>

              <div className="landingWindow">
                {preview === "shot" ? (
                  <div className="landingShotStage">
                    <div className="landingShotFrame">
                      <img
                        src={windowShot}
                        alt="Paiku window with a folder, a Markdown note, and a terminal"
                      />
                    </div>
                    <ul className="landingCallouts">
                      <li>
                        <Icon name="account_tree" />
                        <span className="landingCalloutCopy">
                          <strong>File tree</strong>
                          The folder you opened
                        </span>
                      </li>
                      <li>
                        <Icon name="menu_book" />
                        <span className="landingCalloutCopy">
                          <strong>Markdown preview</strong>
                          Read-only, beside the terminal
                        </span>
                      </li>
                      <li>
                        <Icon name="terminal" />
                        <span className="landingCalloutCopy">
                          <strong>Terminal</strong>
                          Claude and Codex in this window
                        </span>
                      </li>
                    </ul>
                  </div>
                ) : (
                  <div className="landingDesk">
                    <div className="landingDeskBar">
                      <span className="landingTraffic" aria-hidden="true">
                        <i />
                        <i />
                        <i />
                      </span>
                      <span className="landingDeskPath">
                        <Icon name="folder" />
                        {deskRoute === "terminal" ? "my-app" : "~/Paiku"}
                      </span>
                      <div className="landingRoutePills" role="tablist" aria-label="Paiku routes">
                        {DESK_ROUTES.map((route) => (
                          <button
                            key={route}
                            type="button"
                            role="tab"
                            aria-selected={deskRoute === route}
                            onClick={() => {
                              setDeskRoute(route);
                              setFileId(
                                route === "shelves" ? "preferences" : route === "skills" ? "p-ceo" : "readme"
                              );
                            }}
                          >
                            {route === "mcp" ? "MCP" : route[0].toUpperCase() + route.slice(1)}
                          </button>
                        ))}
                      </div>
                    </div>
                    <div
                      className={`landingDeskGrid${deskRoute === "terminal" ? " isTerminal" : ""}${deskRoute === "mcp" ? " isMcp" : ""}`}
                    >
                      {deskRoute === "mcp" ? (
                        <div className="landingDeskMcp">
                          <h3>Connect</h3>
                          <p>
                            personal-os-mcp can list shelves, search notes, and write them. The
                            Connect screen has the setup prompt. Agents can also read ~/Paiku on
                            disk and leave MCP off.
                          </p>
                          <pre>
                            <span>server:</span> personal-os-mcp{"\n"}
                            <span>tools:</span> list_shelves, search_context, get_note, upsert_note
                          </pre>
                        </div>
                      ) : (
                        <>
                          <div className="landingTree" role="listbox" aria-label="Open files">
                            <div className="landingTreeHead">
                              <span>{deskRoute === "terminal" ? "Folder" : deskRoute}</span>
                              <span>{deskRoute === "terminal" ? "Files" : "Markdown"}</span>
                            </div>
                            {deskFiles.map((item) => (
                              <button
                                key={item.id}
                                type="button"
                                className="landingFile"
                                aria-selected={item.id === file.id}
                                onClick={() => setFileId(item.id)}
                              >
                                <Icon name={item.icon} />
                                <span>{item.label}</span>
                              </button>
                            ))}
                          </div>
                          <div className="landingPreview">
                            <div className="landingPreviewHead">
                              <code>{file.path}</code>
                              <span>Read-only preview</span>
                            </div>
                            <div className="landingPreviewBody">
                              {file.lines.map((line) => (
                                <div key={line}>{line}</div>
                              ))}
                            </div>
                          </div>
                          {deskRoute === "terminal" ? (
                            <div className="landingTerm">
                              <div className="landingTermHead">
                                <span>
                                  <Icon name="terminal" />
                                  Terminal
                                </span>
                                <span className="landingTermPresets">
                                  {(
                                    [
                                      ["claude", "claude"],
                                      ["codex", "codex"],
                                      ["links", "skill links"],
                                    ] as const
                                  ).map(([id, label]) => (
                                    <button
                                      key={id}
                                      type="button"
                                      aria-pressed={termId === id}
                                      onClick={() => setTermId(id)}
                                    >
                                      {label}
                                    </button>
                                  ))}
                                </span>
                              </div>
                              <pre>{TERM_PRESETS[termId]}</pre>
                            </div>
                          ) : null}
                        </>
                      )}
                    </div>
                  </div>
                )}
              </div>
            </div>
          </div>
        </section>

        <section className="landingWrap landingSplit">
          <article className="landingCard">
            <span className="landingCardIcon">
              <Icon name="bolt" />
            </span>
            <h2>Light on purpose</h2>
            <p>
              Paiku is a native Mac app: a real window, a real file tree, and a real terminal. It
              stays light while Claude Code, Cursor, or another agent does the heavy work right
              beside your files.
            </p>
            <dl className="landingFacts">
              <div>
                <dt>Native</dt>
                <dd>Real window</dd>
              </div>
              <div>
                <dt>Local</dt>
                <dd>Real file tree</dd>
              </div>
              <div>
                <dt>Direct</dt>
                <dd>Real terminal</dd>
              </div>
            </dl>
          </article>

          <article className="landingCard">
            <div className="landingCardTitle">
              <h2>Skills</h2>
              <code>skills/&lt;slug&gt;/SKILL.md</code>
            </div>
            <p>
              A skill is one job, written once as Markdown at <code>skills/&lt;slug&gt;/SKILL.md</code>.
              Paiku links that folder into Claude, Cursor, and the other agents it already
              connects, so they can follow the file. Edit it in the pack. The link still points at
              it.
            </p>
            <div className="landingTabs" role="tablist" aria-label="Connected agents">
              {AGENTS.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={item.id === agent.id}
                  onClick={() => setAgentId(item.id)}
                >
                  <Icon name={item.icon} />
                  {item.label}
                </button>
              ))}
            </div>
            <p className="landingLinkRow">
              <span>{agent.from}</span>
              <span>→ {agent.to}</span>
            </p>
          </article>
        </section>

        <section id="shelves" className="landingBand">
          <div className="landingWrap">
            <div className="landingSectionHead">
              <h2>Shelves</h2>
              <p>
                Give every agent the same memory. A shelf is a topic you want them to remember:
                how you like to work, routines, goals, work, and personal life.
              </p>
              <p>
                Each note is a Markdown file in <code>shelves/&lt;shelf&gt;/</code> inside the pack
                folder. Paiku reads that folder. Add your own. Every agent sees the same files.
              </p>
            </div>
            <div className="landingShelfGrid">
              <div className="landingShelfButtons">
                {SHELVES.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className="landingShelf"
                    aria-pressed={item.id === shelf.id}
                    onClick={() => setShelfId(item.id)}
                  >
                    <Icon name={item.icon} />
                    <span>{item.id}</span>
                  </button>
                ))}
              </div>
              <div className="landingShelfPreview">
                <div className="landingShelfPreviewHead">
                  <code>~/Paiku/shelves/{shelf.id}/</code>
                  <span>Shared across all agents</span>
                </div>
                <p>{shelf.desc}</p>
                <code className="landingShelfFiles">{shelf.files}</code>
              </div>
            </div>
          </div>
        </section>

        <section id="skills" className="landingWrap landingSkillsSection">
          <div className="landingSectionHead">
            <h2>
              Bundled skills <span className="landingCount">8</span>
            </h2>
            <p>These come with Paiku, seeded once. Change them or delete them. They stay yours.</p>
          </div>
          <div className="landingSkillExample">
            <h3>What you type</h3>
            <p>
              Open the project in Claude Code, Cursor, or Codex and tell the agent to follow{" "}
              <code>p-ceo</code>. In Claude that is <code>/p-ceo</code>.
            </p>
            <p className="landingSkillPrompt">
              Add annual billing. Teams pay once a year and can invite five people.
            </p>
            <ol>
              <li>
                <span>
                  That sentence is clear enough to start. If you had typed “make billing better”,{" "}
                  <code>p-grill</code> would ask who pays, what done looks like, and what to leave
                  out. You answer in the chat. Nothing is built until those answers are solid.
                </span>
              </li>
              <li>
                <span>
                  <code>p-ceo</code> splits it into features: the pricing page, yearly checkout, and
                  inviting five teammates. It writes what each one must do.
                </span>
              </li>
              <li>
                <span>
                  Each feature gets a team led by <code>p-pm</code>. <code>p-dev</code> builds it
                  in the repo. <code>p-qa</code> checks it against that write-up. The PM keeps the
                  team going until the check passes.
                </span>
              </li>
            </ol>
            <p>
              A bug is the same conversation: “Checkout fails when the card is expired.” For a
              one-line fix you can skip the split and say follow <code>p-dev</code>, with the
              problem in one paragraph. <code>p-qa</code> still checks it.
            </p>
            <p>
              <code>p-helper</code> is how you say “remember that we ship on Thursdays.”{" "}
              <code>p-writing-skill</code> writes a new skill, such as your release checklist.{" "}
              <code>p-feature-skill</code> keeps the research for one feature, such as annual
              billing, in a folder the next session can read.
            </p>
          </div>
          <ul className="landingSkills">
            {BUNDLED_SKILLS.map(([slug, line]) => (
              <li key={slug}>
                <header>
                  <code>{slug}</code>
                  <span>SKILL.md</span>
                </header>
                <p>{line}</p>
              </li>
            ))}
          </ul>
        </section>

        <section id="mcp" className="landingBand">
          <div className="landingWrap">
            <article className="landingMcp">
              <div>
                <h2>
                  MCP server <code>personal-os-mcp</code>
                </h2>
                <p>
                  When an agent should search and update those notes itself, Paiku includes the
                  Personal OS MCP server (<code>personal-os-mcp</code>). The Connect screen has the
                  setup prompt. Agents can also read the pack folder on disk and leave MCP off.
                </p>
              </div>
              <div className="landingMcpPanel">
                <div className="landingMcpHead">
                  <span>Mode preview</span>
                  <div className="landingTabs" role="group" aria-label="MCP mode">
                    <button type="button" aria-pressed={mcpOn} onClick={() => setMcpOn(true)}>
                      MCP On
                    </button>
                    <button type="button" aria-pressed={!mcpOn} onClick={() => setMcpOn(false)}>
                      Disk Only
                    </button>
                  </div>
                </div>
                {mcpOn ? (
                  <pre>
                    <span>server:</span> personal-os-mcp{"\n"}
                    <span>tools:</span> list_shelves, search_context, get_note, upsert_note{"\n"}
                    <span>status:</span> Agent can search and update notes
                  </pre>
                ) : (
                  <pre>
                    <span>server:</span> off{"\n"}
                    <span>access:</span> Direct filesystem read (~/Paiku){"\n"}
                    <span>status:</span> Agents read the folder and leave MCP off
                  </pre>
                )}
              </div>
            </article>
          </div>
        </section>
      </main>

      <footer className="landingFoot">
        <div className="landingFrame">
          <p>
            <strong>Paiku</strong>
            <span>· Local-first native desk · ~/Paiku</span>
          </p>
          <div className="landingActions">
            <a href={RELEASES_URL} target="_blank" rel="noopener noreferrer">
              Releases
            </a>
            <a className="landingGhost" href={COFFEE_URL} target="_blank" rel="noopener noreferrer">
              <Icon name="local_cafe" />
              Buy me a coffee
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
