//! Application menus — File / View / Paiku.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

pub struct MenuActions {
    pub change_pack: Sel,
    pub open_terminal_folder: Sel,
    pub go_to_file: Sel,
    pub open_pack_folder: Sel,
    pub check_updates: Sel,
    pub preferences: Sel,
    pub restore_session: Sel,
    pub install_agent_hooks: Sel,
    pub new_terminal_tab: Sel,
    pub close_tab: Sel,
}

impl MenuActions {
    pub fn standard() -> Self {
        Self {
            change_pack: sel!(changePackFolder:),
            open_terminal_folder: sel!(openTerminalFolder:),
            go_to_file: sel!(goToFile:),
            open_pack_folder: sel!(openPackFolder:),
            check_updates: sel!(checkForUpdates:),
            preferences: sel!(showPreferences:),
            restore_session: sel!(restorePreviousSession:),
            install_agent_hooks: sel!(installAgentHooks:),
            new_terminal_tab: sel!(termAddTab:),
            close_tab: sel!(termCloseTabOrPreview:),
        }
    }
}

pub struct InstalledMenus {
    pub restore_previous: Retained<NSMenuItem>,
    pub check_updates: Retained<NSMenuItem>,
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
    let check_updates;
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
        check_updates = check;
        let prefs = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Preferences…"),
            Some(actions.preferences),
            &NSString::from_str(","),
        );
        prefs.setTarget(Some(target));
        app_menu.addItem(&prefs);
        let install_hooks = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Install Agent Hooks…"),
            Some(actions.install_agent_hooks),
            &NSString::from_str(""),
        );
        install_hooks.setTarget(Some(target));
        app_menu.addItem(&install_hooks);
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
        let go_to_file = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Go to File…"),
            Some(actions.go_to_file),
            &NSString::from_str("p"),
        );
        go_to_file.setTarget(Some(target));
        file_menu.addItem(&go_to_file);
        file_menu.addItem(&NSMenuItem::separatorItem(mtm));
        // FR3: ⌘T new Terminal tab; ⌘W closes preview first else Terminal tab (not Quit).
        let new_tab = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("New Terminal Tab"),
            Some(actions.new_terminal_tab),
            &NSString::from_str("t"),
        );
        new_tab.setTarget(Some(target));
        file_menu.addItem(&new_tab);
        let close_tab = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Close Tab"),
            Some(actions.close_tab),
            &NSString::from_str("w"),
        );
        close_tab.setTarget(Some(target));
        file_menu.addItem(&close_tab);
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
    InstalledMenus {
        restore_previous,
        check_updates,
    }
}

pub fn set_restore_previous_enabled(item: &NSMenuItem, enabled: bool) {
    unsafe {
        item.setEnabled(enabled);
    }
}
