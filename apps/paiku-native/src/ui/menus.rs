//! Application menus — File / View / Paiku.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

pub struct MenuActions {
    pub change_pack: Sel,
    pub open_terminal_folder: Sel,
    pub open_pack_folder: Sel,
    pub check_updates: Sel,
    pub preferences: Sel,
    pub restore_session: Sel,
}

impl MenuActions {
    pub fn standard() -> Self {
        Self {
            change_pack: sel!(changePackFolder:),
            open_terminal_folder: sel!(openTerminalFolder:),
            open_pack_folder: sel!(openPackFolder:),
            check_updates: sel!(checkForUpdates:),
            preferences: sel!(showPreferences:),
            restore_session: sel!(restorePreviousSession:),
        }
    }
}

pub struct InstalledMenus {
    pub restore_previous: Retained<NSMenuItem>,
}

pub fn install_menus(
    app: &NSApplication,
    mtm: MainThreadMarker,
    actions: &MenuActions,
    target: &AnyObject,
) -> InstalledMenus {
    let menubar = NSMenu::new(mtm);

    let app_menu_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    unsafe {
        // Standard About panel (name + CFBundleShortVersionString from Info.plist).
        app_menu.addItem(&NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("About Paiku"),
            Some(sel!(orderFrontStandardAboutPanel:)),
            &NSString::from_str(""),
        ));
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let check = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Check for Updates…"),
            Some(actions.check_updates),
            &NSString::from_str(""),
        );
        check.setTarget(Some(target));
        app_menu.addItem(&check);
        let prefs = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Preferences…"),
            Some(actions.preferences),
            &NSString::from_str(","),
        );
        prefs.setTarget(Some(target));
        app_menu.addItem(&prefs);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        // Standard quit — `terminate:` hits applicationWillTerminate (session save).
        app_menu.addItem(&NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Quit Paiku"),
            Some(sel!(terminate:)),
            &NSString::from_str("q"),
        ));
        app_menu_item.setSubmenu(Some(&app_menu));
        menubar.addItem(&app_menu_item);
    }

    let file_item = NSMenuItem::new(mtm);
    let file_menu = NSMenu::new(mtm);
    let restore_previous;
    unsafe {
        file_item.setTitle(&NSString::from_str("File"));
        let change = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Change Pack Folder…"),
            Some(actions.change_pack),
            &NSString::from_str(""),
        );
        change.setTarget(Some(target));
        file_menu.addItem(&change);
        let open_term = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Open Terminal Folder…"),
            Some(actions.open_terminal_folder),
            &NSString::from_str("o"),
        );
        open_term.setTarget(Some(target));
        file_menu.addItem(&open_term);
        file_menu.addItem(&NSMenuItem::separatorItem(mtm));
        restore_previous = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Restore Previous Session"),
            Some(actions.restore_session),
            &NSString::from_str("O"),
        );
        // Explicit ⌘⇧O (uppercase "O" alone is ambiguous next to Open's ⌘O).
        restore_previous
            .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
        restore_previous.setTarget(Some(target));
        file_menu.addItem(&restore_previous);
        file_item.setSubmenu(Some(&file_menu));
        menubar.addItem(&file_item);
    }

    let view_item = NSMenuItem::new(mtm);
    let view_menu = NSMenu::new(mtm);
    unsafe {
        view_item.setTitle(&NSString::from_str("View"));
        let open_pack = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Open Pack Folder"),
            Some(actions.open_pack_folder),
            &NSString::from_str(""),
        );
        open_pack.setTarget(Some(target));
        view_menu.addItem(&open_pack);
        view_item.setSubmenu(Some(&view_menu));
        menubar.addItem(&view_item);
    }

    unsafe {
        app.setMainMenu(Some(&menubar));
    }
    let _: Retained<NSMenu> = menubar;
    InstalledMenus { restore_previous }
}

pub fn set_restore_previous_enabled(item: &NSMenuItem, enabled: bool) {
    unsafe {
        item.setEnabled(enabled);
    }
}
