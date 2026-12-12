//! Workspace file tree — Apple HIG `NSOutlineView` inset source-list look (not row-button stopgap).
//!
//! Uses **Inset** style (not `SourceList`): SourceList is view-based-only on modern macOS and
//! crashes cell-based outlines on expand. Selection actions are deferred off the
//! `selectionDidChange:` stack so reveal/expand cannot re-enter RefCell / AppKit mid-callback.

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::{
    NSControlTextEditingDelegate, NSMenu, NSMenuItem, NSOutlineView, NSOutlineViewDataSource,
    NSOutlineViewDelegate, NSScrollView, NSTableColumn, NSTableViewStyle, NSView,
};
use objc2_foundation::{
    NSIndexSet, NSInteger, NSNotification, NSPoint, NSRect, NSSize, NSString,
};
use paiku_host::workspace_fs::{self, EntryKind};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::theme::Rgb;
use super::tokens;

const MAX_NODES: usize = 400;

struct TreeItemIvars {
    path: RefCell<String>,
    name: RefCell<String>,
    is_dir: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuTreeItem"]
    #[ivars = TreeItemIvars]
    struct TreeItem;

    unsafe impl NSObjectProtocol for TreeItem {}
);

impl TreeItem {
    fn new(mtm: MainThreadMarker, path: String, name: String, is_dir: bool) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TreeItemIvars {
            path: RefCell::new(path),
            name: RefCell::new(name),
            is_dir: Cell::new(is_dir),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn path(&self) -> String {
        self.ivars().path.borrow().clone()
    }

    fn name(&self) -> String {
        self.ivars().name.borrow().clone()
    }

    fn is_dir(&self) -> bool {
        self.ivars().is_dir.get()
    }
}

struct TreeSourceIvars {
    root: RefCell<Option<PathBuf>>,
    roots: RefCell<Vec<Retained<TreeItem>>>,
    children: RefCell<HashMap<String, Vec<Retained<TreeItem>>>>,
    node_count: Cell<usize>,
    target: Cell<Option<*const AnyObject>>,
    /// ObjC selector invoked on selection (default `termOutlineSelect:`).
    select_action: Cell<Option<objc2::runtime::Sel>>,
    pending: RefCell<Option<(String, bool)>>,
    quiet: Cell<bool>,
    /// Top-level dir names omitted from the root listing (when applicable).
    hidden_top_level: Cell<&'static [&'static str]>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuTreeSource"]
    #[ivars = TreeSourceIvars]
    struct TreeSource;

    unsafe impl NSObjectProtocol for TreeSource {}

    unsafe impl NSControlTextEditingDelegate for TreeSource {}

    unsafe impl NSOutlineViewDataSource for TreeSource {
        #[unsafe(method(outlineView:numberOfChildrenOfItem:))]
        fn number_of_children(
            &self,
            _ov: &NSOutlineView,
            item: Option<&AnyObject>,
        ) -> NSInteger {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                match item {
                    None => self
                        .ivars()
                        .roots
                        .try_borrow()
                        .map(|r| r.len() as NSInteger)
                        .unwrap_or(0),
                    Some(obj) => {
                        let Some(node) = obj.downcast_ref::<TreeItem>() else {
                            return 0;
                        };
                        if !node.is_dir() {
                            return 0;
                        }
                        self.ensure_children(node).len() as NSInteger
                    }
                }
            }));
            match result {
                Ok(n) => n,
                Err(_) => {
                    eprintln!("paiku outline numberOfChildren panic (suppressed)");
                    0
                }
            }
        }

        #[unsafe(method_id(outlineView:child:ofItem:))]
        fn child(
            &self,
            _ov: &NSOutlineView,
            index: NSInteger,
            item: Option<&AnyObject>,
        ) -> Retained<AnyObject> {
            let mtm = MainThreadMarker::from(self);
            let idx = index as usize;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                match item {
                    None => self
                        .ivars()
                        .roots
                        .try_borrow()
                        .ok()
                        .and_then(|r| r.get(idx).cloned()),
                    Some(obj) => obj.downcast_ref::<TreeItem>().and_then(|node| {
                        self.ensure_children(node).get(idx).cloned()
                    }),
                }
            }));
            match result {
                Ok(Some(t)) => Retained::into_super(Retained::into_super(t)),
                Ok(None) => {
                    let dummy = TreeItem::new(mtm, String::new(), String::new(), false);
                    Retained::into_super(Retained::into_super(dummy))
                }
                Err(_) => {
                    eprintln!("paiku outline child:ofItem: panic (suppressed)");
                    let dummy = TreeItem::new(mtm, String::new(), String::new(), false);
                    Retained::into_super(Retained::into_super(dummy))
                }
            }
        }

        #[unsafe(method(outlineView:isItemExpandable:))]
        fn is_expandable(&self, _ov: &NSOutlineView, item: &AnyObject) -> bool {
            item.downcast_ref::<TreeItem>()
                .map(|n| n.is_dir())
                .unwrap_or(false)
        }

        #[unsafe(method_id(outlineView:objectValueForTableColumn:byItem:))]
        fn object_value(
            &self,
            _ov: &NSOutlineView,
            _column: Option<&NSTableColumn>,
            item: Option<&AnyObject>,
        ) -> Option<Retained<AnyObject>> {
            let name = item
                .and_then(|o| o.downcast_ref::<TreeItem>())
                .map(|n| n.name())
                .unwrap_or_default();
            let s = NSString::from_str(&name);
            Some(Retained::into_super(Retained::into_super(s)))
        }
    }

    unsafe impl NSOutlineViewDelegate for TreeSource {
        #[unsafe(method(outlineViewSelectionDidChange:))]
        fn selection_did_change(&self, notification: &NSNotification) {
            if self.ivars().quiet.get() {
                return;
            }
            let Some(obj) = notification.object() else {
                return;
            };
            let Ok(ov) = obj.downcast::<NSOutlineView>() else {
                return;
            };
            let row = ov.selectedRow();
            if row < 0 {
                return;
            }
            let Some(item) = ov.itemAtRow(row) else {
                return;
            };
            let Some(node) = item.downcast_ref::<TreeItem>() else {
                return;
            };
            let path = node.path();
            let is_dir = node.is_dir();
            if path.is_empty() {
                return;
            }
            if let Ok(mut pending) = self.ivars().pending.try_borrow_mut() {
                *pending = Some((path, is_dir));
            } else {
                return;
            }
            let Some(target) = self.ivars().target.get() else {
                return;
            };
            // Direct msg_send only — never `performSelector:withObject:` for void
            // actions (ARM64 UB; selection appears to no-op → empty preview hint).
            // Defer off the selectionDidChange stack so open/reveal/expand cannot
            // re-enter the outline (RefCell / AppKit mid-callback crash).
            let action = self
                .ivars()
                .select_action
                .get()
                .unwrap_or(sel!(termOutlineSelect:));
            let target_addr = target as usize;
            DispatchQueue::main().exec_async(move || {
                let target = target_addr as *const AnyObject;
                if target.is_null() {
                    return;
                }
                unsafe {
                    if action == sel!(skillsOutlineSelect:) {
                        let _: () = msg_send![
                            &*target,
                            skillsOutlineSelect: Option::<&AnyObject>::None
                        ];
                    } else if action == sel!(shelvesOutlineSelect:) {
                        let _: () = msg_send![
                            &*target,
                            shelvesOutlineSelect: Option::<&AnyObject>::None
                        ];
                    } else {
                        let _: () = msg_send![
                            &*target,
                            termOutlineSelect: Option::<&AnyObject>::None
                        ];
                    }
                }
            });
        }
    }
);

impl TreeSource {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TreeSourceIvars {
            root: RefCell::new(None),
            roots: RefCell::new(Vec::new()),
            children: RefCell::new(HashMap::new()),
            node_count: Cell::new(0),
            target: Cell::new(None),
            select_action: Cell::new(None),
            pending: RefCell::new(None),
            quiet: Cell::new(false),
            hidden_top_level: Cell::new(&[]),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn ensure_children(&self, node: &TreeItem) -> Vec<Retained<TreeItem>> {
        let path = node.path();
        if let Ok(children) = self.ivars().children.try_borrow() {
            if let Some(cached) = children.get(&path) {
                return cached.clone();
            }
        } else {
            return Vec::new();
        }
        let Some(root) = self
            .ivars()
            .root
            .try_borrow()
            .ok()
            .and_then(|r| r.clone())
        else {
            return Vec::new();
        };
        if self.ivars().node_count.get() >= MAX_NODES {
            return Vec::new();
        }
        let mtm = MainThreadMarker::from(self);
        let entries = workspace_fs::list_dir(&root, &path).unwrap_or_default();
        let mut kids = Vec::new();
        for e in entries {
            if self.ivars().node_count.get() >= MAX_NODES {
                break;
            }
            let is_dir = matches!(e.kind, EntryKind::Dir);
            let item = TreeItem::new(mtm, e.path.clone(), e.name.clone(), is_dir);
            self.ivars()
                .node_count
                .set(self.ivars().node_count.get() + 1);
            kids.push(item);
        }
        if let Ok(mut children) = self.ivars().children.try_borrow_mut() {
            children.insert(path, kids.clone());
        }
        kids
    }

    fn reload_root(&self, root: Option<PathBuf>) {
        if let Ok(mut slot) = self.ivars().root.try_borrow_mut() {
            *slot = root.clone();
        }
        if let Ok(mut children) = self.ivars().children.try_borrow_mut() {
            children.clear();
        }
        if let Ok(mut roots) = self.ivars().roots.try_borrow_mut() {
            roots.clear();
        }
        self.ivars().node_count.set(0);
        if let Ok(mut pending) = self.ivars().pending.try_borrow_mut() {
            *pending = None;
        }
        let Some(root) = root else {
            return;
        };
        let mtm = MainThreadMarker::from(self);
        let entries = workspace_fs::hide_top_level_dirs(
            workspace_fs::list_dir(&root, "").unwrap_or_default(),
            self.ivars().hidden_top_level.get(),
        );
        let mut roots = Vec::new();
        for e in entries {
            if self.ivars().node_count.get() >= MAX_NODES {
                break;
            }
            let is_dir = matches!(e.kind, EntryKind::Dir);
            let item = TreeItem::new(mtm, e.path.clone(), e.name.clone(), is_dir);
            self.ivars()
                .node_count
                .set(self.ivars().node_count.get() + 1);
            roots.push(item);
        }
        if let Ok(mut slot) = self.ivars().roots.try_borrow_mut() {
            *slot = roots;
        }
    }

    fn take_pending(&self) -> Option<(String, bool)> {
        self.ivars()
            .pending
            .try_borrow_mut()
            .ok()
            .and_then(|mut p| p.take())
    }

    fn set_target(&self, target: *const AnyObject) {
        self.ivars().target.set(Some(target));
    }
}

pub struct FileTreePanel {
    pub scroll: Retained<NSScrollView>,
    outline: Retained<NSOutlineView>,
    source: Retained<TreeSource>,
}

impl FileTreePanel {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(tokens::TREE_WIDTH, 100.0)
                )
            ];
            s.setHasVerticalScroller(true);
            s.setHasHorizontalScroller(false);
            s.setAutohidesScrollers(true);
            s.setBorderType(objc2_app_kit::NSBorderType::NoBorder);
            s.setDrawsBackground(true);
            s.setBackgroundColor(&tokens::cream());
            s
        };

        let column = unsafe {
            let c = NSTableColumn::alloc(mtm);
            let c: Retained<NSTableColumn> =
                msg_send![c, initWithIdentifier: &*NSString::from_str("name")];
            c
        };
        column.setMinWidth(80.0);
        column.setWidth(tokens::TREE_WIDTH - 16.0);

        let outline = unsafe {
            let o = NSOutlineView::alloc(mtm);
            let o: Retained<NSOutlineView> = msg_send![
                o,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0))
            ];
            o.setHeaderView(None);
            o.addTableColumn(&column);
            o.setOutlineTableColumn(Some(&column));
            // Inset (not SourceList): SourceList requires view-based tables and can
            // SIGABRT/crash cell-based outlines when expanding disclosure triangles.
            o.setStyle(NSTableViewStyle::Inset);
            o.setRowHeight(tokens::row_h());
            o.setAllowsMultipleSelection(false);
            o.setAllowsEmptySelection(true);
            o.setBackgroundColor(&tokens::cream());
            o
        };

        let source = TreeSource::new(mtm);
        unsafe {
            let ds = ProtocolObject::<dyn NSOutlineViewDataSource>::from_ref(&*source);
            let dg = ProtocolObject::<dyn NSOutlineViewDelegate>::from_ref(&*source);
            outline.setDataSource(Some(ds));
            outline.setDelegate(Some(dg));
            scroll.setDocumentView(Some(outline.as_ref()));
        }

        Self {
            scroll,
            outline,
            source,
        }
    }

    pub fn view(&self) -> &NSView {
        self.scroll.as_ref()
    }

    pub fn outline_ptr(&self) -> *const std::ffi::c_void {
        Retained::as_ptr(&self.outline) as *const std::ffi::c_void
    }

    pub fn root_names(&self) -> Vec<String> {
        self.source
            .ivars()
            .roots
            .try_borrow()
            .map(|r| r.iter().map(|n| n.name()).collect())
            .unwrap_or_default()
    }

    pub fn apply_theme(&self, bg: Rgb, _fg: Rgb) {
        let color = bg.ns_color();
        unsafe {
            self.scroll.setDrawsBackground(true);
            self.scroll.setBackgroundColor(&color);
            self.outline.setBackgroundColor(&color);
        }
        self.apply_type_scale();
    }

    pub fn apply_type_scale(&self) {
        let font = crate::ui::fonts::ui_font(tokens::font_tree());
        unsafe {
            self.outline.setRowHeight(tokens::row_h());
            let columns = self.outline.tableColumns();
            if columns.count() > 0 {
                let column = columns.objectAtIndex(0);
                let cell: *mut AnyObject = msg_send![&*column, dataCell];
                if !cell.is_null() {
                    let _: () = msg_send![cell, setFont: &*font];
                }
            }
            self.outline.reloadData();
        }
    }

    pub fn wire_target(&self, target: &AnyObject) {
        self.wire_target_action(target, sel!(termOutlineSelect:));
    }

    pub fn wire_target_action(&self, target: &AnyObject, action: objc2::runtime::Sel) {
        self.source.set_target(target as *const AnyObject);
        self.source.ivars().select_action.set(Some(action));
    }

    /// Omit these top-level directories on the next [`Self::reload`] (files are kept).
    pub fn set_hidden_top_level(&self, names: &'static [&'static str]) {
        self.source.ivars().hidden_top_level.set(names);
    }

    pub fn reload(&self, root: Option<&Path>) {
        self.source
            .ivars()
            .quiet
            .set(true);
        self.source.reload_root(root.map(|p| p.to_path_buf()));
        self.outline.reloadData();
        self.source.ivars().quiet.set(false);
    }

    pub fn take_pending_selection(&self) -> Option<(String, bool)> {
        self.source.take_pending()
    }

    /// Path for the outline clicked row (context menu) or selected row.
    pub fn context_target(&self) -> Option<(String, bool)> {
        unsafe {
            let clicked: NSInteger = msg_send![&*self.outline, clickedRow];
            let row = if clicked >= 0 {
                clicked
            } else {
                self.outline.selectedRow()
            };
            self.path_at_row(row)
        }
    }

    pub fn path_at_row(&self, row: NSInteger) -> Option<(String, bool)> {
        if row < 0 {
            return None;
        }
        unsafe {
            let item: Option<&AnyObject> = msg_send![&*self.outline, itemAtRow: row];
            let item = item?;
            let ti = &*(item as *const AnyObject as *const TreeItem);
            Some((ti.path(), ti.is_dir()))
        }
    }

    /// Install explorer context menu (Copy Path / Rename / Delete / …).
    pub fn install_context_menu(&self, mtm: MainThreadMarker, target: &AnyObject) {
        let menu = NSMenu::new(mtm);
        unsafe {
            // Auto-enable so AppDelegate validateMenuItem can gate Open in Browser.
            menu.setAutoenablesItems(true);
            let items = [
                ("Copy Path", sel!(termTreeCopyAbs:)),
                ("Copy Relative Path", sel!(termTreeCopyRel:)),
                ("Add to Terminal", sel!(termTreeAddToTerminal:)),
                ("Reveal in Finder", sel!(termTreeReveal:)),
                ("Open in Browser", sel!(termTreeOpenBrowser:)),
            ];
            for (title, action) in items {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(action),
                    &NSString::from_str(""),
                );
                item.setTarget(Some(target));
                menu.addItem(&item);
            }
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            for (title, action) in [
                ("Rename…", sel!(termTreeRename:)),
                ("Delete…", sel!(termTreeDelete:)),
            ] {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(action),
                    &NSString::from_str(""),
                );
                item.setTarget(Some(target));
                menu.addItem(&item);
            }
            self.outline.setMenu(Some(&menu));
        }
    }

    pub fn clear_selection(&self) {
        self.source.ivars().quiet.set(true);
        unsafe {
            self.outline.deselectAll(None);
        }
        self.source.ivars().quiet.set(false);
    }

    /// Expand parents and select `relative` in the outline (FR4). Non-fatal on miss.
    pub fn reveal_relative_path(&self, relative: &str) -> bool {
        let rel = relative.replace('\\', "/");
        if rel.is_empty() {
            return false;
        }
        self.source.ivars().quiet.set(true);
        let ok = self.reveal_relative_path_inner(&rel);
        self.source.ivars().quiet.set(false);
        ok
    }

    fn reveal_relative_path_inner(&self, rel: &str) -> bool {
        let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return false;
        }

        let mut parent: Option<Retained<TreeItem>> = None;
        let mut current_path = String::new();
        for (i, part) in parts.iter().enumerate() {
            if !current_path.is_empty() {
                current_path.push('/');
            }
            current_path.push_str(part);
            let is_last = i + 1 == parts.len();

            let found = match parent.as_ref() {
                None => self
                    .source
                    .ivars()
                    .roots
                    .try_borrow()
                    .ok()
                    .and_then(|roots| {
                        roots
                            .iter()
                            .find(|n| n.path() == current_path)
                            .cloned()
                    }),
                Some(p) => self
                    .source
                    .ensure_children(p)
                    .into_iter()
                    .find(|n| n.path() == current_path),
            };
            let Some(item) = found else {
                return false;
            };

            if !is_last {
                if item.is_dir() {
                    unsafe {
                        let _: () = msg_send![&*self.outline, expandItem: &*item];
                    }
                } else {
                    return false;
                }
                parent = Some(item);
            } else {
                unsafe {
                    let row: NSInteger = msg_send![&*self.outline, rowForItem: &*item];
                    if row < 0 {
                        return false;
                    }
                    self.outline.selectRowIndexes_byExtendingSelection(
                        &NSIndexSet::indexSetWithIndex(row as usize),
                        false,
                    );
                    self.outline.scrollRowToVisible(row);
                }
                return true;
            }
        }
        false
    }
}
