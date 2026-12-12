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

const DESK_FILES = [
  {
    id: "preferences",
    path: "~/Paiku/shelves/preferences/style.md",
    label: "shelves/preferences/style.md",
    icon: "description",
    lines: [
      "# Engineering Preferences",
      "- Keep functions small and pure where possible.",
      "- Prefer explicit types over implicit inference in public APIs.",
      "- Never add dependencies without checking if stdlib covers it.",
    ],
  },
  {
    id: "ai-collab",
    path: "~/Paiku/shelves/ai-collaboration/rules.md",
    label: "shelves/ai-collaboration/rules.md",
    icon: "description",
    lines: [
      "# AI Collaboration Rules",
      "- Always read existing tests before proposing a refactor.",
      "- Ask before running destructive git or database commands.",
      "- Summarize changed files at the end of each task.",
    ],
  },
  {
    id: "routines",
    path: "~/Paiku/shelves/routines/daily.md",
    label: "shelves/routines/daily.md",
    icon: "description",
    lines: [
      "# Daily Routines",
      "- Morning: review open PRs and check overnight CI runs.",
      "- End of day: log open threads in shelves/work/handoff.md.",
    ],
  },
  {
    id: "p-ceo",
    path: "~/Paiku/skills/p-ceo/SKILL.md",
    label: "skills/p-ceo/SKILL.md",
    icon: "bolt",
    lines: [
      "--- name: p-ceo ---",
      "# Set direction and write requirements",
      "1. Clarify the user outcome and non-goals before scoping tasks.",
      "2. Write crisp acceptance criteria for /p-pm and /p-dev.",
    ],
  },
  {
    id: "p-dev",
    path: "~/Paiku/skills/p-dev/SKILL.md",
    label: "skills/p-dev/SKILL.md",
    icon: "bolt",
    lines: [
      "--- name: p-dev ---",
      "# Implement what the requirements say",
      "1. Read shelves/preferences/ and the slice spec.",
      "2. Build the smallest clean diff and run verification.",
    ],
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
    label: "Other Agents",
    icon: "terminal",
    from: "~/.agents/skills",
    to: "~/Paiku/skills",
  },
] as const;

const TERM_PRESETS = {
  claude: `~/project $ claude "Run /p-dev on the auth slice"
> Reading ~/Paiku/shelves/preferences/style.md ...
> Following linked skill ~/Paiku/skills/p-dev/SKILL.md
> Ready beside your files.`,
  cursor: `~/project $ cursor .
> Detected linked skills in ~/.cursor/skills -> ~/Paiku/skills
> Context loaded: preferences, ai-collaboration, work`,
  sync: `~/project $ ls -la ~/.claude/skills
lrwxr-xr-x  p-ceo -> ~/Paiku/skills/p-ceo
lrwxr-xr-x  p-dev -> ~/Paiku/skills/p-dev
lrwxr-xr-x  p-qa  -> ~/Paiku/skills/p-qa`,
} as const;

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
  const [fileId, setFileId] = useState<(typeof DESK_FILES)[number]["id"]>("preferences");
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

  const file = DESK_FILES.find((item) => item.id === fileId) ?? DESK_FILES[0];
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
              <h1>A light native desk for Claude Code, Cursor, and the terminal.</h1>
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
                  <img
                    src={windowShot}
                    alt="Paiku window with a folder, a Markdown note, and a terminal"
                  />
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
                        ~/Paiku
                      </span>
                      <span className="landingDeskBadge">Linked: Claude · Cursor</span>
                    </div>
                    <div className="landingDeskGrid">
                      <div className="landingTree" role="listbox" aria-label="Paiku pack files">
                        <div className="landingTreeHead">
                          <span>Pack Explorer</span>
                          <span>Markdown</span>
                        </div>
                        {DESK_FILES.map((item) => (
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
                      <div className="landingDeskMain">
                        <div className="landingPreview">
                          <div className="landingPreviewHead">
                            <code>{file.path}</code>
                            <span>Click files on the left to inspect</span>
                          </div>
                          <div className="landingPreviewBody">
                            {file.lines.map((line) => (
                              <div key={line}>{line}</div>
                            ))}
                          </div>
                        </div>
                        <div className="landingTerm">
                          <div className="landingTermHead">
                            <span>
                              <Icon name="terminal" />
                              Embedded Terminal — zsh
                            </span>
                            <span className="landingTermPresets">
                              {(
                                [
                                  ["claude", "claude"],
                                  ["cursor", "cursor"],
                                  ["sync", "ls -la ~/.claude/skills"],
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
                      </div>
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
