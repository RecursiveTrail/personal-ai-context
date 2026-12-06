# Paiku Terminal Workspace UX Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Skin the whole Terminal page with curated theme tokens, move Preferences under Paiku after Updates, add selection → `path:lines` Add/Copy, and make tree | preview | terminal resizable via drag splitters.

**Architecture:** Pure TS helpers for chrome tokens and line refs; CSS custom properties on `.terminalPage`; a small `PaneSplitter` for session-only widths; FilePreview selection toolbar calling `terminalWrite` / clipboard; Rust menu rebuild so Preferences follows Check for Updates. Spec: `docs/superpowers/specs/2026-12-06-paiku-terminal-workspace-ux-design.md`.

**Tech Stack:** React 19 + Vitest (`apps/desktop/src`); Tauri 2 menus (`apps/desktop/src-tauri`); existing `terminal_write` / `TerminalPrefs` (no prefs schema change for pane widths).

## Global Constraints

- Theme skin applies only to `#/terminal` (`.terminalPage`), not Shelves/Skills/global chrome.
- Curated token packs for Soft / Solarized Dark / Monokai; custom derives chrome from fg/bg/cursor.
- Line-ref format: `relative/path:12-34` or `relative/path:12` for a single line.
- Selection source: text selection in **code** preview only (not markdown V1).
- No active session → Add disabled; Copy still works.
- Drag splitters for tree | preview | terminal; widths session-only (do not write `paiku-terminal.json`).
- Preferences under Paiku (macOS) / Help (non-macOS) **after** Check for Updates; remove from File; keep `CmdOrCtrl+,`.
- Do not edit `AGENTS.md` / `docs/agent-kb/` until asked after the last task.
- Ignore `._*` AppleDouble files under `apps/desktop` if they appear on exFAT.

## File structure

| Path | Role |
| --- | --- |
| `apps/desktop/src/lib/terminalChrome.ts` | Curated chrome tokens + CSS var map from `TerminalTheme` |
| `apps/desktop/src/lib/terminalChrome.test.ts` | Token / CSS var tests |
| `apps/desktop/src/lib/lineRef.ts` | `formatLineRef` + selection → line range from DOM |
| `apps/desktop/src/lib/lineRef.test.ts` | Line-ref unit tests |
| `apps/desktop/src/lib/terminalTheme.ts` | Unchanged xterm ANSI maps (consumed as today) |
| `apps/desktop/src/components/PaneSplitter.tsx` | Vertical drag handle |
| `apps/desktop/src/components/PaneSplitter.test.tsx` | Drag / callback tests |
| `apps/desktop/src/components/FilePreview.tsx` | Selection toolbar; Add/Copy callbacks |
| `apps/desktop/src/components/FilePreview.test.tsx` | Selection toolbar / ref tests |
| `apps/desktop/src/components/TerminalPage.tsx` | CSS vars, splitters, wire Add → `terminalWrite` |
| `apps/desktop/src/components/TerminalPage.test.tsx` | Theme vars + Add integration |
| `apps/desktop/src/App.css` | `--term-*` consumers; splitter styles; min widths |
| `apps/desktop/src-tauri/src/lib.rs` | Menu: Preferences after Updates, not under File |
| `apps/desktop/README.md` | Brief Terminal UX note if needed |
| `CHANGELOG.md` | Unreleased note |
| Spec status → approved after plan lands |

---

### Task 1: Chrome token helper (TDD)

**Files:**
- Create: `apps/desktop/src/lib/terminalChrome.ts`
- Create: `apps/desktop/src/lib/terminalChrome.test.ts`

**Interfaces:**
- Consumes: `TerminalTheme` from `./tauriApi`
- Produces:
  - `export type TerminalChromeTokens = { background: string; surface: string; surfaceElevated: string; border: string; foreground: string; muted: string; accent: string; selection: string; danger: string }`
  - `export function chromeTokens(theme: TerminalTheme): TerminalChromeTokens`
  - `export function chromeCssVars(tokens: TerminalChromeTokens): Record<string, string>` — keys like `"--term-bg"`, `"--term-surface"`, …

- [ ] **Step 1: Write the failing test**

Create `apps/desktop/src/lib/terminalChrome.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import { DEFAULT_THEME, presetTheme } from "./terminalTheme";
import { chromeCssVars, chromeTokens } from "./terminalChrome";

describe("chromeTokens", () => {
  it("returns curated Soft (default) pack", () => {
    const t = chromeTokens(DEFAULT_THEME);
    expect(t.background).toBe("#eff1f5");
    expect(t.foreground).toBe("#4c4f69");
    expect(t.accent).toBe("#dc8a78");
    expect(t.danger).toBe("#d20f39");
    expect(t.surface).toBe("#e6e9ef");
    expect(t.surfaceElevated).toBe("#dce0e8");
    expect(t.border).toBe("#ccd0da");
    expect(t.muted).toBe("#6c6f85");
    expect(t.selection).toBe("#acb0be");
  });

  it("returns curated Solarized Dark pack", () => {
    const t = chromeTokens(presetTheme("solarized-dark")!);
    expect(t.background).toBe("#002b36");
    expect(t.surface).toBe("#073642");
    expect(t.foreground).toBe("#839496");
    expect(t.accent).toBe("#93a1a1");
    expect(t.danger).toBe("#dc322f");
  });

  it("returns curated Monokai pack", () => {
    const t = chromeTokens(presetTheme("monokai")!);
    expect(t.background).toBe("#272822");
    expect(t.surface).toBe("#1e1f1c");
    expect(t.foreground).toBe("#f8f8f2");
    expect(t.accent).toBe("#f8f8f0");
    expect(t.danger).toBe("#f92672");
  });

  it("derives custom from fg/bg/cursor", () => {
    const t = chromeTokens({
      preset: "custom",
      fontFamily: "monospace",
      fontSize: 14,
      foreground: "#eeeeee",
      background: "#111111",
      cursor: "#00ffaa",
    });
    expect(t.background).toBe("#111111");
    expect(t.foreground).toBe("#eeeeee");
    expect(t.accent).toBe("#00ffaa");
    expect(t.surface).not.toBe("#111111");
    expect(t.muted).toBeTruthy();
    expect(t.danger).toBeTruthy();
  });
});

describe("chromeCssVars", () => {
  it("maps tokens to --term-* custom properties", () => {
    const vars = chromeCssVars(chromeTokens(DEFAULT_THEME));
    expect(vars["--term-bg"]).toBe("#eff1f5");
    expect(vars["--term-fg"]).toBe("#4c4f69");
    expect(vars["--term-surface"]).toBe("#e6e9ef");
    expect(vars["--term-surface-elevated"]).toBe("#dce0e8");
    expect(vars["--term-border"]).toBe("#ccd0da");
    expect(vars["--term-muted"]).toBe("#6c6f85");
    expect(vars["--term-accent"]).toBe("#dc8a78");
    expect(vars["--term-selection"]).toBe("#acb0be");
    expect(vars["--term-danger"]).toBe("#d20f39");
  });
});
```

- [ ] **Step 2: Run test to verify it fails**

```sh
npm test -w @personal-os/desktop -- --run src/lib/terminalChrome.test.ts
```

Expected: FAIL (module not found)

- [ ] **Step 3: Write minimal implementation**

Create `apps/desktop/src/lib/terminalChrome.ts` with:

- Exact Soft / Solarized / Monokai packs matching the tests above (fill remaining Solarized/Monokai fields):

| Preset | surfaceElevated | border | muted | selection |
| --- | --- | --- | --- | --- |
| Soft | `#dce0e8` | `#ccd0da` | `#6c6f85` | `#acb0be` |
| Solarized | `#094352` | `#586e75` | `#657b83` | `#073642` |
| Monokai | `#3e3d32` | `#49483e` | `#75715e` | `#49483e` |

- For `custom` (and unknown preset): `background`/`foreground`/`accent=cursor` from theme; `surface` = mix bg toward fg ~8%; `surfaceElevated` ~14%; `border` ~22%; `muted` = mix fg toward bg ~35%; `selection` = surfaceElevated; `danger` = `#e64553` (neutral fallback).
- Mixing: implement a tiny `mixHex(a, b, t)` (0–1 toward b) parsing 6-digit hex only; invalid hex falls back to the input strings without crashing.

```ts
export function chromeCssVars(tokens: TerminalChromeTokens): Record<string, string> {
  return {
    "--term-bg": tokens.background,
    "--term-surface": tokens.surface,
    "--term-surface-elevated": tokens.surfaceElevated,
    "--term-border": tokens.border,
    "--term-fg": tokens.foreground,
    "--term-muted": tokens.muted,
    "--term-accent": tokens.accent,
    "--term-selection": tokens.selection,
    "--term-danger": tokens.danger,
  };
}
```

- [ ] **Step 4: Run test to verify it passes**

```sh
npm test -w @personal-os/desktop -- --run src/lib/terminalChrome.test.ts
```

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/lib/terminalChrome.ts apps/desktop/src/lib/terminalChrome.test.ts
git commit -m "$(cat <<'EOF'
Add curated Terminal chrome token packs.

EOF
)"
```

---

### Task 2: Apply theme skin on Terminal page

**Files:**
- Modify: `apps/desktop/src/components/TerminalPage.tsx`
- Modify: `apps/desktop/src/App.css` (terminal workspace / tree / preview / tabs / status)
- Modify: `apps/desktop/src/components/TerminalPage.test.tsx`

**Interfaces:**
- Consumes: `chromeTokens`, `chromeCssVars` from Task 1
- Produces: `.terminalPage` receives inline `style={chromeCssVars(...)}`; CSS uses `var(--term-*)`

- [ ] **Step 1: Write the failing test**

In `TerminalPage.test.tsx`, add (adjust mocks to match existing harness):

```ts
it("sets --term-* CSS vars on the terminal page from theme", async () => {
  // after prefs load with DEFAULT_THEME / Soft
  const page = await screen.findByRole("region", { name: "Terminal" });
  // section.terminalPage may be the region
  expect(page.style.getPropertyValue("--term-bg")).toBe("#eff1f5");
  expect(page.style.getPropertyValue("--term-accent")).toBe("#dc8a78");
});
```

If the existing test file uses a different query for the page root, assert on the element that will carry `className="terminalPage"`.

- [ ] **Step 2: Run test to verify it fails**

```sh
npm test -w @personal-os/desktop -- --run src/components/TerminalPage.test.tsx
```

Expected: FAIL (missing CSS vars)

- [ ] **Step 3: Wire vars + CSS**

In `TerminalPage.tsx`, on the `<section className="terminalPage">`:

```tsx
style={prefs ? chromeCssVars(chromeTokens(prefs.theme)) : undefined}
```

In `App.css`, under Terminal workspace rules, replace local uses of `--surface`, `--line`, `--ink`, `--outline`, `--danger`, `--primary` **inside** `.terminalPage` descendants (file tree, preview, tab bars, status, empty, header chrome that lives on the page) with:

- `var(--term-bg)` / `var(--term-surface)` / `var(--term-surface-elevated)`
- `var(--term-border)` / `var(--term-fg)` / `var(--term-muted)`
- `var(--term-accent)` / `var(--term-selection)` / `var(--term-danger)`

Also set on `.terminalPage` itself: `background: var(--term-bg); color: var(--term-fg);`.

Do **not** change global `:root` tokens or non-terminal routes.

For code selection highlight in preview, add:

```css
.terminalPage .fileCodeView ::selection {
  background: var(--term-selection);
  color: var(--term-fg);
}
```

- [ ] **Step 4: Run tests**

```sh
npm test -w @personal-os/desktop -- --run src/components/TerminalPage.test.tsx
```

Expected: PASS (including new assertion)

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/TerminalPage.test.tsx apps/desktop/src/App.css
git commit -m "$(cat <<'EOF'
Skin Terminal page chrome with theme CSS variables.

EOF
)"
```

---

### Task 3: Line-ref helpers (TDD)

**Files:**
- Create: `apps/desktop/src/lib/lineRef.ts`
- Create: `apps/desktop/src/lib/lineRef.test.ts`

**Interfaces:**
- Produces:
  - `export function formatLineRef(path: string, startLine: number, endLine: number): string`
  - `export function lineRangeFromSelection(root: ParentNode, selection: Selection | null): { start: number; end: number } | null`
  - Path normalization: backslashes → `/` in `formatLineRef`

- [ ] **Step 1: Write the failing test**

```ts
import { describe, expect, it } from "vitest";
import { formatLineRef, lineRangeFromSelection } from "./lineRef";

describe("formatLineRef", () => {
  it("formats a range and a single line", () => {
    expect(formatLineRef("src/a.ts", 12, 34)).toBe("src/a.ts:12-34");
    expect(formatLineRef("src/a.ts", 12, 12)).toBe("src/a.ts:12");
  });

  it("normalizes slashes and swaps inverted ranges", () => {
    expect(formatLineRef("src\\a.ts", 34, 12)).toBe("src/a.ts:12-34");
  });
});

describe("lineRangeFromSelection", () => {
  it("maps selection endpoints to 1-based line numbers via .fileCodeLine", () => {
    const root = document.createElement("div");
    root.innerHTML = `
      <div class="fileCodeLine"><span class="fileCodeText">one</span></div>
      <div class="fileCodeLine"><span class="fileCodeText">two</span></div>
      <div class="fileCodeLine"><span class="fileCodeText">three</span></div>
    `;
    const t0 = root.querySelectorAll(".fileCodeText")[0].firstChild!;
    const t2 = root.querySelectorAll(".fileCodeText")[2].firstChild!;
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    const range = document.createRange();
    range.setStart(t0, 0);
    range.setEnd(t2, 2);
    sel.addRange(range);
    expect(lineRangeFromSelection(root, sel)).toEqual({ start: 1, end: 3 });
    sel.removeAllRanges();
    expect(lineRangeFromSelection(root, sel)).toBeNull();
  });
});
```

- [ ] **Step 2: Run test to verify it fails**

```sh
npm test -w @personal-os/desktop -- --run src/lib/lineRef.test.ts
```

Expected: FAIL (module not found)

- [ ] **Step 3: Implement**

```ts
export function formatLineRef(path: string, startLine: number, endLine: number): string {
  const p = path.replace(/\\/g, "/");
  const a = Math.min(startLine, endLine);
  const b = Math.max(startLine, endLine);
  return a === b ? `${p}:${a}` : `${p}:${a}-${b}`;
}

export function lineRangeFromSelection(
  root: ParentNode,
  selection: Selection | null,
): { start: number; end: number } | null {
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return null;
  const range = selection.getRangeAt(0);
  if (!root.contains(range.commonAncestorContainer)) return null;
  const lines = Array.from(root.querySelectorAll(".fileCodeLine"));
  if (lines.length === 0) return null;
  const startNode =
    range.startContainer.nodeType === Node.ELEMENT_NODE
      ? (range.startContainer as Element)
      : range.startContainer.parentElement;
  const endNode =
    range.endContainer.nodeType === Node.ELEMENT_NODE
      ? (range.endContainer as Element)
      : range.endContainer.parentElement;
  if (!startNode || !endNode) return null;
  const startEl = startNode.closest(".fileCodeLine");
  const endEl = endNode.closest(".fileCodeLine");
  if (!startEl || !endEl) return null;
  const start = lines.indexOf(startEl) + 1;
  const end = lines.indexOf(endEl) + 1;
  if (start < 1 || end < 1) return null;
  return { start: Math.min(start, end), end: Math.max(start, end) };
}
```

- [ ] **Step 4: Run test to verify it passes**

```sh
npm test -w @personal-os/desktop -- --run src/lib/lineRef.test.ts
```

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/lib/lineRef.ts apps/desktop/src/lib/lineRef.test.ts
git commit -m "$(cat <<'EOF'
Add path:line ref helpers for file preview selection.

EOF
)"
```

---

### Task 4: FilePreview selection toolbar + Add/Copy

**Files:**
- Modify: `apps/desktop/src/components/FilePreview.tsx`
- Create: `apps/desktop/src/components/FilePreview.test.tsx`
- Modify: `apps/desktop/src/components/TerminalPage.tsx`
- Modify: `apps/desktop/src/App.css`
- Modify: `apps/desktop/src/components/TerminalPage.test.tsx` (Add → `terminalWrite`)

**Interfaces:**
- Consumes: `formatLineRef`, `lineRangeFromSelection` from Task 3; `terminalWrite` from `tauriApi`
- Produces: `FilePreview` props:
  - `onAddToTerminal?: (ref: string) => void`
  - `canAddToTerminal?: boolean` (default false)
  - Existing `relativePath`, `onClose`

- [ ] **Step 1: Write failing FilePreview tests**

Create `FilePreview.test.tsx` that mocks `readWorkspaceFile` to return `{ kind: "text", path: "a.ts", content: "one\ntwo\nthree\n" }`, renders `<FilePreview relativePath="src/a.ts" onClose={() => {}} canAddToTerminal onAddToTerminal={vi.fn()} />`, programmatically selects lines 1–2 in `.fileCodeView`, fires `mouseup`, then:

- Expect toolbar with buttons **Add to Terminal** and **Copy**
- Click Copy → `navigator.clipboard.writeText` called with `src/a.ts:1-2`
- Click Add → `onAddToTerminal` called with `src/a.ts:1-2`
- With `canAddToTerminal={false}`, Add button is disabled

Stub clipboard like `ConnectMcp.test.tsx`.

- [ ] **Step 2: Run test to verify it fails**

```sh
npm test -w @personal-os/desktop -- --run src/components/FilePreview.test.tsx
```

Expected: FAIL

- [ ] **Step 3: Implement toolbar in FilePreview**

- Only for code view (`!isMarkdown` and text content).
- On `mouseup` on the code root: compute range; if non-null, set local state `{ start, end }` and show toolbar (`role="toolbar"`, `aria-label="Selection actions"`).
- Buttons: Add to Terminal (`disabled={!canAddToTerminal}`), Copy.
- Dismiss on Escape (window keydown), click outside toolbar/preview body, or collapsed selection.
- Copy uses `navigator.clipboard.writeText(formatLineRef(...))`.

Wire in `TerminalPage.tsx`:

```tsx
<FilePreview
  relativePath={previewPath}
  onClose={() => setPreviewPath(null)}
  canAddToTerminal={Boolean(activeId)}
  onAddToTerminal={(ref) => {
    if (!activeId) return;
    void terminalWrite(activeId, `${ref} `);
  }}
/>
```

Add a TerminalPage test that mocks `terminalWrite` and asserts it receives the ref when Add is clicked (reuse selection setup or call the callback via the preview test’s pattern).

CSS: `.selectionToolbar` absolute/fixed near preview; use `--term-*` colors.

- [ ] **Step 4: Run tests**

```sh
npm test -w @personal-os/desktop -- --run src/components/FilePreview.test.tsx src/components/TerminalPage.test.tsx
```

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/components/FilePreview.tsx apps/desktop/src/components/FilePreview.test.tsx apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/TerminalPage.test.tsx apps/desktop/src/App.css
git commit -m "$(cat <<'EOF'
Add selection line-ref Add/Copy on file preview.

EOF
)"
```

---

### Task 5: Resizable panes (PaneSplitter)

**Files:**
- Create: `apps/desktop/src/components/PaneSplitter.tsx`
- Create: `apps/desktop/src/components/PaneSplitter.test.tsx`
- Modify: `apps/desktop/src/components/TerminalPage.tsx`
- Modify: `apps/desktop/src/App.css`
- Modify: `apps/desktop/src/components/TerminalPage.test.tsx`
- Modify: `apps/desktop/src/components/FileTree.tsx` only if width must become a prop (prefer controlling width from TerminalPage wrapper)

**Interfaces:**
- Produces:
  - `PaneSplitter` props: `{ orientation?: "vertical"; onDrag: (deltaPx: number) => void; "aria-label": string }`
  - TerminalPage session state: `treeWidth: number` (default 220), `previewWidth: number` (default 360 when open)
  - Constants: `MIN_TREE = 140`, `MIN_PREVIEW = 200`, `MIN_TERMINAL = 200`

- [ ] **Step 1: Write failing PaneSplitter test**

```ts
import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { PaneSplitter } from "./PaneSplitter";

describe("PaneSplitter", () => {
  it("reports horizontal drag deltas", () => {
    const onDrag = vi.fn();
    const { getByRole } = render(
      <PaneSplitter aria-label="Resize tree" onDrag={onDrag} />,
    );
    const handle = getByRole("separator", { name: "Resize tree" });
    fireEvent.pointerDown(handle, { clientX: 100, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 140, pointerId: 1 });
    expect(onDrag).toHaveBeenCalledWith(40);
    fireEvent.pointerUp(window, { pointerId: 1 });
  });
});
```

- [ ] **Step 2: Run test to verify it fails**

```sh
npm test -w @personal-os/desktop -- --run src/components/PaneSplitter.test.tsx
```

Expected: FAIL

- [ ] **Step 3: Implement splitter + layout**

`PaneSplitter.tsx`: `role="separator"`, `aria-orientation="vertical"`, `tabIndex={0}` optional; on pointerdown set capture, pointermove → `onDrag(clientX - lastX)` updating lastX, pointerup releases. Class `paneSplitter`.

In `TerminalPage` workspace:

```tsx
<div className="terminalWorkspace">
  <div className="fileTreeColumn" style={{ width: prefs.fileTreeOpen ? treeWidth : 36, flex: "none" }}>
    <FileTree ... />
  </div>
  <PaneSplitter
    aria-label={previewPath ? "Resize file tree" : "Resize file tree and terminal"}
    onDrag={(dx) => {
      setTreeWidth((w) => clamp(w + dx, MIN_TREE, /* leave room */));
    }}
  />
  {previewPath ? (
    <>
      <div className="filePreviewColumn" style={{ width: previewWidth, flex: "none" }}>
        <FilePreview ... />
      </div>
      <PaneSplitter
        aria-label="Resize preview and terminal"
        onDrag={(dx) => setPreviewWidth((w) => clamp(w + dx, MIN_PREVIEW, ...))}
      />
    </>
  ) : null}
  <div className="terminalMainColumn" style={{ flex: 1, minWidth: MIN_TERMINAL }}>
    ...
  </div>
</div>
```

Clamp so tree + preview + mins never exceed `terminalWorkspace.clientWidth` (read from a ref on drag). After drag end (pointerup), dispatch a `window` `resize` event or call a small callback so `XtermPane` refits (existing listener on `resize`).

Remove fixed `width: 220px` from `.fileTreeSidebar` when parent sets width (sidebar `width: 100%; height: 100%`). Preview column: `.filePreviewPane { width: 100%; flex: 1; }` inside the column.

Do **not** persist widths to prefs.

Add a TerminalPage test that finds separators and asserts widths change after pointer drag (lightweight).

- [ ] **Step 4: Run tests**

```sh
npm test -w @personal-os/desktop -- --run src/components/PaneSplitter.test.tsx src/components/TerminalPage.test.tsx
```

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/components/PaneSplitter.tsx apps/desktop/src/components/PaneSplitter.test.tsx apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/TerminalPage.test.tsx apps/desktop/src/components/FileTree.tsx apps/desktop/src/App.css
git commit -m "$(cat <<'EOF'
Add draggable splitters for Terminal workspace panes.

EOF
)"
```

---

### Task 6: Preferences menu after Check for Updates

**Files:**
- Modify: `apps/desktop/src-tauri/src/lib.rs` (`build_app_menu` / helpers ~649–720)
- Modify comments that say File → Preferences
- Modify: `apps/desktop/src/components/TerminalPage.tsx` comment “File → Preferences” if present
- Optional: small Rust unit test only if menu helpers are extractable without Tauri runtime; otherwise verify via code review + manual smoke

**Interfaces:**
- Produces: `insert_item_after_updates(menu, prefs_item)` used on macOS Paiku menu and non-macOS Help menu

- [ ] **Step 1: Adjust menu construction**

In `build_app_menu`:

1. **File** branch: prepend only `open` and `change_pack` — **do not** prepend `prefs`.
2. File fallback `SubmenuBuilder`: `.item(&open).item(&change_pack)` only (no prefs).
3. After placing `check_updates` on Paiku (macOS) or Help (other), insert `prefs` **immediately after** the updates item.
4. Implement helper analogous to `insert_check_updates_in_app_menu`:

```rust
fn insert_after_check_updates(
    submenu: &tauri::menu::Submenu<tauri::Wry>,
    prefs: &impl tauri::menu::IsMenuItem<tauri::Wry>,
) -> tauri::Result<()> {
    let items = submenu.items()?;
    let updates_idx = items.iter().position(|item| match item {
        MenuItemKind::MenuItem(mi) => mi.id() == MENU_CHECK_UPDATES
            || mi.text().map(|t| t == "Check for Updates…").unwrap_or(false),
        _ => false,
    });
    match updates_idx {
        Some(idx) => submenu.insert(prefs, idx + 1)?,
        None => submenu.append(prefs)?,
    }
    Ok(())
}
```

(Use the correct Tauri 2 API for menu item id comparison already used in this crate; if `mi.id()` is not comparable that way, match on text `"Check for Updates…"` only.)

5. Fallback paths that create Help must `.item(&check_updates).item(&prefs)`.
6. macOS fallback that only inserts updates must also insert prefs after it.
7. Update doc comments: Preferences under Paiku/Help after Updates, not File.

- [ ] **Step 2: Compile check**

```sh
cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml
```

Expected: success

- [ ] **Step 3: Frontend comment / test copy**

Update any test or comment that says `File → Preferences` to `Preferences…` / Paiku menu (e.g. TerminalPage.test “opens Preferences from the menu event”).

```sh
npm test -w @personal-os/desktop -- --run src/components/TerminalPage.test.tsx
```

Expected: PASS

- [ ] **Step 4: Commit**

```bash
git add apps/desktop/src-tauri/src/lib.rs apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/TerminalPage.test.tsx
git commit -m "$(cat <<'EOF'
Move Preferences menu item after Check for Updates.

EOF
)"
```

---

### Task 7: Docs + changelog + spec status

**Files:**
- Modify: `CHANGELOG.md` (Unreleased)
- Modify: `apps/desktop/README.md` (short Terminal section note: theme skins page, splitters, selection line refs, Preferences location)
- Modify: `docs/superpowers/specs/2026-12-06-paiku-terminal-workspace-ux-design.md` — Status: `approved`

- [ ] **Step 1: Edit changelog / README / spec status**

Unreleased bullets (adapt wording):

- Terminal page uses curated theme chrome (tree, preview, tabs).
- Draggable splitters between tree, preview, and terminal.
- Select code in preview → Add to Terminal / Copy as `path:lines`.
- Preferences… lives under Paiku/Help after Check for Updates….

- [ ] **Step 2: Run focused desktop tests once more**

```sh
npm test -w @personal-os/desktop -- --run src/lib/terminalChrome.test.ts src/lib/lineRef.test.ts src/components/PaneSplitter.test.tsx src/components/FilePreview.test.tsx src/components/TerminalPage.test.tsx
```

Expected: PASS

- [ ] **Step 3: Commit**

```bash
git add CHANGELOG.md apps/desktop/README.md docs/superpowers/specs/2026-12-06-paiku-terminal-workspace-ux-design.md
git commit -m "$(cat <<'EOF'
Document Terminal workspace UX polish.

EOF
)"
```

---

## Spec coverage (self-review)

| Spec requirement | Task |
| --- | --- |
| Curated chrome tokens / CSS vars on `.terminalPage` | 1–2 |
| Custom derive fallbacks | 1 |
| xterm path unchanged | 2 (no change to `toXtermTheme`) |
| Drag splitters tree \| preview \| terminal | 5 |
| Session-only widths | 5 |
| `path:start-end` / single line; text selection; toolbar | 3–4 |
| Add → active PTY; Copy; disabled Add without session | 4 |
| Code preview only for refs | 4 |
| Preferences after Updates; remove from File | 6 |
| Docs / changelog | 7 |

No prefs schema change for widths. No markdown line mapping. No new presets beyond token polish.
