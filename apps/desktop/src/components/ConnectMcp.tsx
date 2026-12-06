import { useEffect, useState } from "react";
import { cursorMcpSnippet } from "../lib/cursorMcpSnippet";
import { mcpSetupPrompt } from "../lib/mcpSetupPrompt";
import { mcpConnectInfo, type McpConnectInfo } from "../lib/tauriApi";

export function ConnectMcp() {
  const [info, setInfo] = useState<McpConnectInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiedPrompt, setCopiedPrompt] = useState(false);
  const [copiedJson, setCopiedJson] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void mcpConnectInfo()
      .then((value) => {
        if (!cancelled) {
          setInfo(value);
          setError(null);
        }
      })
      .catch((e) => {
        if (!cancelled) {
          setInfo(null);
          setError(String(e));
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const prompt = info ? mcpSetupPrompt(info) : "";
  const snippet = info ? cursorMcpSnippet(info) : "";

  const copyPrompt = async () => {
    if (!prompt) return;
    await navigator.clipboard.writeText(prompt);
    setCopiedPrompt(true);
    window.setTimeout(() => setCopiedPrompt(false), 1500);
  };

  const copyJson = async () => {
    if (!snippet) return;
    await navigator.clipboard.writeText(snippet);
    setCopiedJson(true);
    window.setTimeout(() => setCopiedJson(false), 1500);
  };

  return (
    <section className="connect-page" aria-label="Connect MCP">
      <p className="connect-lead">
        Copy this prompt into Claude, Cursor CLI, or Antigravity to wire up Personal OS MCP.
      </p>
      {error ? (
        <p role="alert" className="error">
          {error}
        </p>
      ) : null}
      {info ? (
        <>
          <pre className="connect-snippet connect-prompt">{prompt}</pre>
          <div className="connect-actions">
            <button type="button" onClick={() => void copyPrompt()}>
              {copiedPrompt ? "Copied" : "Copy prompt"}
            </button>
          </div>
          <details className="connect-json">
            <summary>Cursor MCP JSON</summary>
            <pre className="connect-snippet">{snippet}</pre>
            <div className="connect-actions">
              <button type="button" onClick={() => void copyJson()}>
                {copiedJson ? "Copied" : "Copy JSON"}
              </button>
            </div>
          </details>
        </>
      ) : null}
    </section>
  );
}
