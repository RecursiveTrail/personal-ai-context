import { useEffect, useRef, useState, type FormEvent } from "react";
import { DownloadIcon, MoreIcon } from "./components/Icons.js";
import { Modal } from "./components/Modal.js";
import { SettingsPanel } from "./components/SettingsPanel.js";
import { AudioCapture } from "./components/AudioCapture.js";
import { HowTo } from "./components/HowTo.js";
import { LandingPage } from "./components/LandingPage.js";
import { InstallGuide } from "./components/InstallGuide.js";
import { LedgerView } from "./components/LedgerView.js";
import { ColorSwatches, ShelfDetail } from "./components/ShelfDetail.js";
import { ShelvesHub } from "./components/ShelvesHub.js";
import { formatBytes } from "./display.js";
import { readCaptureFile } from "./lib/ingestFile.js";
import { applyConfirmedImport } from "./lib/applyImport.js";
import { buildPluginZip, downloadPackZip } from "./lib/exportZip.js";
import { NOT_A_PACK, previewPluginImport, type ImportPreview } from "./lib/importPlugin.js";
import { PLUGIN_ZIP_NAME } from "./lib/pluginFiles.js";
import bundledServer from "./generated/plugin-server.js?raw";
import { setPendingDraft } from "./pendingDraft.js";
import { parseRoute, shelfHash, type DeskRoute } from "./route.js";
import { maybeSyncNotes } from "./lib/companionSync.js";
import { loadNotes } from "./store/notesStore.js";
import { loadColorMode, saveColorMode } from "./store/settingsStore.js";
import { applyColorMode } from "./theme.js";
import {
  browserLedgerBytes,
  clearLedger,
  createShelf,
  loadShelves,
  SHELF_COLORS,
} from "./store/shelvesStore.js";

export default function App() {
  const [notes, setNotes] = useState(loadNotes);
  const [shelves, setShelves] = useState(loadShelves);
  const [route, setRoute] = useState<DeskRoute>(() => parseRoute(window.location.hash));
  const [menuOpen, setMenuOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [clearOpen, setClearOpen] = useState(false);
  const [banner, setBanner] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [importPreview, setImportPreview] = useState<ImportPreview | null>(null);
  const [colorMode, setColorMode] = useState(loadColorMode);
  const [companion, setCompanion] = useState<"offline" | "synced">("offline");
  const menuRef = useRef<HTMLDivElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  function toggleColorMode() {
    const next = colorMode === "dark" ? "light" : "dark";
    saveColorMode(next);
    applyColorMode(next);
    setColorMode(next);
  }

  function reload() {
    setNotes(loadNotes());
    setShelves(loadShelves());
  }

  function go(hash: string) {
    if (window.location.hash !== hash) window.location.hash = hash;
    setRoute(parseRoute(hash));
  }

  useEffect(() => {
    let active = true;
    let inFlight = false;
    async function sync() {
      if (inFlight) return;
      inFlight = true;
      try {
        const result = await maybeSyncNotes();
        if (!active) return;
        setCompanion(result);
        if (result === "synced") reload();
      } finally {
        inFlight = false;
      }
    }
    void sync();
    window.addEventListener("focus", sync);
    return () => {
      active = false;
      window.removeEventListener("focus", sync);
    };
  }, []);

  useEffect(() => {
    function onHash() {
      setRoute(parseRoute(window.location.hash));
    }
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  useEffect(() => {
    document.title = route.view === "landing" ? "Paiku" : "Personal OS";
  }, [route.view]);

  useEffect(() => {
    if (!menuOpen) return;
    function onPointer(event: MouseEvent) {
      if (!menuRef.current?.contains(event.target as Node)) setMenuOpen(false);
    }
    document.addEventListener("mousedown", onPointer);
    return () => document.removeEventListener("mousedown", onPointer);
  }, [menuOpen]);

  async function handleDownload() {
    setExporting(true);
    setBanner(null);
    try {
      const blob = await buildPluginZip(loadNotes(), loadShelves(), bundledServer);
      downloadPackZip(blob, PLUGIN_ZIP_NAME);
      setMenuOpen(false);
    } catch {
      setBanner("Download failed. Try again.");
    } finally {
      setExporting(false);
    }
  }

  async function handleImportFile(file: File) {
    setBanner(null);
    try {
      const preview = await previewPluginImport(await file.arrayBuffer(), loadNotes(), loadShelves());
      setImportPreview(preview);
    } catch (error) {
      setBanner(error instanceof Error ? error.message : NOT_A_PACK);
    }
  }

  function confirmImport() {
    if (!importPreview) return;
    try {
      applyConfirmedImport(loadNotes(), loadShelves(), importPreview);
      reload();
      setImportPreview(null);
    } catch (error) {
      setBanner(error instanceof Error ? error.message : "Import failed. Try again.");
      setImportPreview(null);
    }
  }

  async function uploadToPreferences(file: File) {
    const result = await readCaptureFile(file);
    if (result.ok) {
      setPendingDraft({ text: result.text, source: result.source });
    } else {
      setPendingDraft({
        text: "",
        source: "text",
        message: result.message,
        messageIsError: true,
      });
    }
    go(shelfHash("preferences"));
  }

  async function pasteToPreferences() {
    try {
      const text = await navigator.clipboard.readText();
      if (!text.trim()) {
        setBanner("Clipboard is empty.");
        return;
      }
      setPendingDraft({ text, source: "clipboard" });
      setBanner(null);
    } catch {
      setPendingDraft({
        text: "",
        source: "clipboard",
        message: "Clipboard access was denied. Paste into the field instead.",
        messageIsError: true,
      });
    }
    go(shelfHash("preferences"));
  }

  const activeShelf =
    route.view === "shelf"
      ? shelves.find((shelf) => shelf.slug === route.slug)
      : undefined;

  if (route.view === "landing") {
    return (
      <LandingPage colorMode={colorMode} onToggleColorMode={toggleColorMode} />
    );
  }

  return (
    <div className="app">
      <header className="topbar">
        <div className="topbarInner">
          <div className="brand">
            <h1>Personal OS</h1>
            <p>Saved in this browser</p>
            <button
              type="button"
              className="brandHome"
              aria-label="Home"
              onClick={() => go("#capture")}
            />
          </div>
          <button type="button" className="landingReturn" onClick={() => go("#/")}>
            Paiku
          </button>
          <nav className="deskNav" aria-label="Desk">
            {(
              [
                ["hub", "#capture", "Desk"],
                ["ledger", "#/ledger", "Ledger"],
                ["audio", "#/audio", "Audio Capture"],
                ["guide", "#/guide", "How to use"],
              ] as const
            ).map(([view, hash, label]) => (
              <button
                key={view}
                type="button"
                className={route.view === view ? "isActive" : ""}
                aria-current={route.view === view ? "page" : undefined}
                onClick={() => go(hash)}
              >
                {label}
              </button>
            ))}
          </nav>
          <div className="topbarTools" ref={menuRef}>
            <span
              className={`companionStatus ${companion === "synced" ? "isOnline" : ""}`}
              role="status"
            >
              {companion === "synced" ? "Companion online" : "Offline (local only)"}
            </span>
            <button
              type="button"
              className="themeSwitch"
              role="switch"
              aria-label="Dark mode"
              aria-checked={colorMode === "dark"}
              onClick={toggleColorMode}
            >
              <span className="themeSwitchThumb" />
            </button>
            <button
              type="button"
              className="iconButton"
              aria-label="Desk menu"
              aria-expanded={menuOpen}
              onClick={() => setMenuOpen((open) => !open)}
            >
              <MoreIcon />
            </button>
            {menuOpen ? (
              <div className="menu menuAlignEnd" role="menu">
                <div className="menuDrawerHead">
                  <strong>Desk menu</strong>
                  <button
                    type="button"
                    className="iconButton"
                    aria-label="Close desk menu"
                    onClick={() => setMenuOpen(false)}
                  >
                    ×
                  </button>
                </div>
                <button type="button" role="menuitem" onClick={() => void handleDownload()} disabled={exporting}>
                  <DownloadIcon />
                  <span>
                    <strong>{exporting ? "Exporting…" : "Download pack"}</strong>
                    <small>Downloads {PLUGIN_ZIP_NAME}</small>
                  </span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    fileRef.current?.click();
                  }}
                >
                  <span>
                    <strong>Import plugin</strong>
                    <small>Merge a downloaded plugin</small>
                  </span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    go("#/guide");
                  }}
                >
                  <span>
                    <strong>How to use</strong>
                    <small>Instructions for this desk</small>
                  </span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    go("#/install");
                  }}
                >
                  <span>
                    <strong>Install guide</strong>
                    <small>Use it in your assistant</small>
                  </span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    setSettingsOpen(true);
                  }}
                >
                  <span>
                    <strong>LLM settings</strong>
                    <small>Key stays in this browser</small>
                  </span>
                </button>
                <p className="menuMeter">Storage: {formatBytes(browserLedgerBytes())} used</p>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    setClearOpen(true);
                  }}
                >
                  <span>
                    <strong>Clear browser cache</strong>
                    <small>Notes and custom shelves</small>
                  </span>
                </button>
              </div>
            ) : null}
          </div>
          {menuOpen ? (
            <button
              type="button"
              className="menuBackdrop"
              aria-label="Close desk menu"
              onClick={() => setMenuOpen(false)}
            />
          ) : null}
        </div>
      </header>

      <main className="desk">
        {banner ? (
          <p className="banner bannerError" role="alert">
            {banner}
          </p>
        ) : null}
        {route.view === "hub" ? (
          <ShelvesHub
            shelves={shelves}
            notes={notes}
            onOpen={(slug) => go(shelfHash(slug))}
            onCreate={() => setCreateOpen(true)}
            onRecord={() => go("#/audio")}
            onUpload={(file) => void uploadToPreferences(file)}
            onPaste={() => void pasteToPreferences()}
          />
        ) : route.view === "ledger" ? (
          <LedgerView
            notes={notes}
            shelves={shelves}
            onOpenShelf={(slug) => go(shelfHash(slug))}
            onChanged={reload}
            onDownload={() => void handleDownload()}
            onCreateShelf={() => setCreateOpen(true)}
            exporting={exporting}
          />
        ) : route.view === "audio" ? (
          <AudioCapture shelves={shelves} onSaved={reload} onStorageError={setBanner} />
        ) : route.view === "guide" ? (
          <HowTo />
        ) : route.view === "install" ? (
          <InstallGuide />
        ) : activeShelf ? (
          <ShelfDetail
            shelf={activeShelf}
            notes={notes.filter((note) => note.shelf === activeShelf.slug)}
            shelves={shelves}
            onBack={() => go("#capture")}
            onChanged={reload}
            onStorageError={setBanner}
            onDeleted={() => {
              reload();
              go("#capture");
            }}
          />
        ) : (
          <div className="missingShelf">
            <p>This shelf is not in this browser.</p>
            <button type="button" className="buttonSecondary" onClick={() => go("#capture")}>
              All shelves
            </button>
          </div>
        )}
      </main>

      <input
        ref={fileRef}
        type="file"
        accept=".zip,application/zip"
        hidden
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (file) void handleImportFile(file);
        }}
      />

      <footer className="deskFooter">
        <p>100% private · Saved in this browser · No telemetry</p>
        <p>Personal OS v1.0 · Local Desk</p>
      </footer>

      {importPreview ? (
        <Modal title="Import plugin" onClose={() => setImportPreview(null)}>
          <p>Added {importPreview.notesToAdd.length}</p>
          <p>Updated {importPreview.notesToUpdate.length}</p>
          <p>Unchanged {importPreview.unchangedCount}</p>
          <p>Left as they are {importPreview.browserOnlyCount}</p>
          <p>Shelves added {importPreview.shelvesToAdd.length}</p>
          <p>Shelves updated {importPreview.shelvesToUpdate.length}</p>
          {importPreview.skippedCount > 0 ? <p>Could not read {importPreview.skippedCount} files.</p> : null}
          {importPreview.shelvesFromFolders ? <p>Shelf details were filled in from the folders.</p> : null}
          {importPreview.canConfirm ? null : <p>This browser already has these notes.</p>}
          <div className="modalActions">
            <button type="button" className="buttonSecondary" onClick={() => setImportPreview(null)}>
              Cancel
            </button>
            <button type="button" className="buttonPrimary" disabled={!importPreview.canConfirm} onClick={() => confirmImport()}>
              Confirm merge
            </button>
          </div>
        </Modal>
      ) : null}
      {settingsOpen ? (
        <Modal title="LLM settings" onClose={() => setSettingsOpen(false)}>
          <SettingsPanel onClose={() => setSettingsOpen(false)} />
        </Modal>
      ) : null}
      {createOpen ? (
        <NewShelfDialog
          onClose={() => setCreateOpen(false)}
          onCreated={(slug) => {
            reload();
            setCreateOpen(false);
            go(shelfHash(slug));
          }}
        />
      ) : null}
      {clearOpen ? (
        <Modal title="Clear this browser ledger?" onClose={() => setClearOpen(false)}>
          <p className="modalCopy">
            This deletes notes and custom shelves stored in this browser. LLM
            settings stay. Download a pack first if you want a backup.
          </p>
          <div className="modalActions">
            <button type="button" className="buttonSecondary" onClick={() => setClearOpen(false)}>
              Cancel
            </button>
            <button
              type="button"
              className="buttonDanger"
              onClick={() => {
                clearLedger();
                reload();
                setClearOpen(false);
                setBanner(null);
                go("#capture");
              }}
            >
              Clear ledger
            </button>
          </div>
        </Modal>
      ) : null}
    </div>
  );
}

function NewShelfDialog({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (slug: string) => void;
}) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [color, setColor] = useState<string>(SHELF_COLORS[0]);
  const [error, setError] = useState("");

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    try {
      const shelf = createShelf({ name, description, color });
      onCreated(shelf.slug);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not create shelf.");
    }
  }

  return (
    <Modal title="New shelf" onClose={onClose}>
      <form className="stackForm" onSubmit={submit}>
        {error ? (
          <p className="banner bannerError" role="alert">
            {error}
          </p>
        ) : null}
        <label className="fieldLabel" htmlFor="shelf-name">
          Shelf name
        </label>
        <input
          id="shelf-name"
          value={name}
          onChange={(event) => setName(event.target.value)}
          required
        />
        <label className="fieldLabel" htmlFor="shelf-description">
          Description
        </label>
        <textarea
          id="shelf-description"
          rows={3}
          value={description}
          onChange={(event) => setDescription(event.target.value)}
        />
        <ColorSwatches name="shelf-color" value={color} onChange={setColor} />
        <div className="modalActions">
          <button type="button" className="buttonSecondary" onClick={onClose}>
            Discard
          </button>
          <button type="submit" className="buttonPrimary">
            Create shelf
          </button>
        </div>
      </form>
    </Modal>
  );
}
