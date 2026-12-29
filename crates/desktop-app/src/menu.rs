// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/menu.rs
// Amac: Native ust menu, komut kimlikleri ve klasor secici.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.11 tek kanonik UI komutlari.
// Bagimli Oldugu Katman: Presentation | Win32

use crate::{native::*, text};
use std::ffi::c_void;
use std::ptr::{null, null_mut};

pub const GENERAL: usize = 301;
pub const BROWSE: usize = 302;
pub const REFRESH: usize = 303;
pub const STOP: usize = 304;
pub const EXIT: usize = 305;
pub const FOCUS: usize = 311;
pub const COPY: usize = 312;
pub const PASTE: usize = 313;
pub const CLEAR: usize = 314;
pub const THEME_BASE: usize = 321;
pub const THEME_LAST: usize = THEME_BASE + 3;
pub const METHOD_BASE: usize = 325;
pub const METHOD_LAST: usize = METHOD_BASE + 1;
pub const THEME_SETTINGS: usize = 327;
pub const THEME_RESET: usize = 328;
pub const CACHE_BASE: usize = 331;
pub const CACHE_LAST: usize = CACHE_BASE + 2;
pub const CACHE_DELETE: usize = 334;
pub const NETWORK: usize = 335;
pub const HELP: usize = 341;
pub const ABOUT: usize = 342;

const MF_POPUP: u32 = 0x0010;
const MF_SEPARATOR: u32 = 0x0800;
const MF_CHECKED: u32 = 0x0008;
const MF_GRAYED: u32 = 0x0001;

#[link(name = "user32")]
extern "system" {
    fn CreateMenu() -> Handle;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, item: usize, text: *const u16) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn SetMenu(hwnd: Hwnd, menu: Handle) -> i32;
    fn DrawMenuBar(hwnd: Hwnd) -> i32;
    fn CheckMenuRadioItem(menu: Handle, first: u32, last: u32, selected: u32, flags: u32) -> i32;
    fn CheckMenuItem(menu: Handle, id: u32, flags: u32) -> u32;
    fn EnableMenuItem(menu: Handle, id: u32, flags: u32) -> i32;
    #[cfg(test)]
    fn GetMenu(hwnd: Hwnd) -> Handle;
    #[cfg(test)]
    fn GetMenuItemCount(menu: Handle) -> i32;
    #[cfg(test)]
    fn GetMenuState(menu: Handle, id: u32, flags: u32) -> u32;
}

struct Owned(Handle);

impl Owned {
    fn new(popup: bool) -> Option<Self> {
        // SAFETY: Creates a new independent Win32 menu handle.
        let handle = unsafe {
            if popup {
                CreatePopupMenu()
            } else {
                CreateMenu()
            }
        };
        (!handle.is_null()).then_some(Self(handle))
    }

    fn item(&self, id: usize, label: &str) -> Option<()> {
        // SAFETY: Valid menu and a synchronous NUL-terminated label.
        (unsafe { AppendMenuW(self.0, 0, id, wide(label).as_ptr()) } != 0).then_some(())
    }

    fn separator(&self) -> Option<()> {
        // SAFETY: Separator takes no string or command ID.
        (unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, null()) } != 0).then_some(())
    }

    fn popup(&self, mut child: Self, label: &str) -> Option<Handle> {
        let handle = child.0;
        // SAFETY: On success the parent owns the submenu; failure retains child ownership.
        if unsafe { AppendMenuW(self.0, MF_POPUP, handle as usize, wide(label).as_ptr()) } == 0 {
            return None;
        }
        child.0 = null_mut();
        Some(handle)
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Only unattached menus remain owned by this guard.
            unsafe { DestroyMenu(self.0) };
        }
    }
}

pub struct Menu {
    hwnd: Hwnd,
    file: Handle,
    view: Handle,
    tools: Handle,
    themes: Handle,
    methods: Handle,
    cache: Handle,
}

impl Menu {
    pub fn attach(hwnd: Hwnd) -> Option<Self> {
        let mut root = Owned::new(false)?;
        let file = Owned::new(true)?;
        file.item(GENERAL, text::GENERAL)?;
        file.item(BROWSE, text::BROWSE)?;
        file.item(REFRESH, text::START)?;
        file.item(STOP, text::STOP)?;
        file.separator()?;
        file.item(EXIT, text::MENU_EXIT)?;
        let file = root.popup(file, text::MENU_FILE)?;

        let edit = Owned::new(true)?;
        edit.item(FOCUS, text::MENU_FOCUS)?;
        edit.item(COPY, text::MENU_COPY)?;
        edit.item(PASTE, text::MENU_PASTE)?;
        edit.item(CLEAR, text::MENU_CLEAR)?;
        root.popup(edit, text::MENU_EDIT)?;

        let view = Owned::new(true)?;
        let themes = Owned::new(true)?;
        for (i, label) in text::THEME_OPTIONS.iter().enumerate() {
            themes.item(THEME_BASE + i, label)?;
        }
        let themes = view.popup(themes, text::MENU_THEME)?;
        let methods = Owned::new(true)?;
        for (i, label) in text::METHOD_OPTIONS.iter().enumerate() {
            methods.item(METHOD_BASE + i, label)?;
        }
        let methods = view.popup(methods, text::MENU_AUTO)?;
        view.item(THEME_SETTINGS, text::MENU_THEME_SETTINGS)?;
        view.item(THEME_RESET, text::RESET_THEME)?;
        let view = root.popup(view, text::MENU_VIEW)?;

        let tools = Owned::new(true)?;
        let cache = Owned::new(true)?;
        for (i, label) in text::CACHE_OPTIONS.iter().enumerate() {
            cache.item(CACHE_BASE + i, label)?;
        }
        let cache = tools.popup(cache, text::MENU_CACHE)?;
        tools.item(CACHE_DELETE, text::CACHE_DELETE)?;
        tools.item(NETWORK, text::NETWORK_OPTION)?;
        let tools = root.popup(tools, text::MENU_TOOLS)?;

        let help = Owned::new(true)?;
        help.item(HELP, text::MENU_HELP_USAGE)?;
        help.item(ABOUT, text::MENU_ABOUT)?;
        root.popup(help, text::MENU_HELP)?;

        // SAFETY: Successful SetMenu attaches ownership to this top-level window.
        if unsafe { SetMenu(hwnd, root.0) } == 0 {
            return None;
        }
        root.0 = null_mut();
        Some(Self {
            hwnd,
            file,
            view,
            tools,
            themes,
            methods,
            cache,
        })
    }

    pub fn appearance(&self, selection: usize, method: usize, settings: bool) {
        // SAFETY: Menu handles belong to the live top-level window; IDs are fixed.
        unsafe {
            CheckMenuRadioItem(
                self.themes,
                THEME_BASE as u32,
                THEME_LAST as u32,
                (THEME_BASE + selection) as u32,
                0,
            );
            CheckMenuRadioItem(
                self.methods,
                METHOD_BASE as u32,
                METHOD_LAST as u32,
                (METHOD_BASE + method) as u32,
                0,
            );
            CheckMenuItem(
                self.view,
                THEME_SETTINGS as u32,
                if settings { MF_CHECKED } else { 0 },
            );
            DrawMenuBar(self.hwnd);
        }
    }

    pub fn search_state(&self, busy: bool, general: bool, cache: usize, network: bool) {
        // SAFETY: Menu handles belong to the live top-level window; IDs are fixed.
        unsafe {
            for id in [GENERAL, BROWSE, REFRESH] {
                EnableMenuItem(self.file, id as u32, if busy { MF_GRAYED } else { 0 });
            }
            EnableMenuItem(self.file, STOP as u32, if busy { 0 } else { MF_GRAYED });
            for id in CACHE_BASE..=CACHE_LAST {
                EnableMenuItem(
                    self.cache,
                    id as u32,
                    if busy || general { MF_GRAYED } else { 0 },
                );
            }
            EnableMenuItem(
                self.tools,
                CACHE_DELETE as u32,
                if busy { MF_GRAYED } else { 0 },
            );
            EnableMenuItem(
                self.tools,
                NETWORK as u32,
                if busy || general { MF_GRAYED } else { 0 },
            );
            CheckMenuRadioItem(
                self.cache,
                CACHE_BASE as u32,
                CACHE_LAST as u32,
                (CACHE_BASE + cache) as u32,
                0,
            );
            CheckMenuItem(
                self.tools,
                NETWORK as u32,
                if network { MF_CHECKED } else { 0 },
            );
            DrawMenuBar(self.hwnd);
        }
    }

    #[cfg(test)]
    pub fn assert_layout(&self) {
        // SAFETY: Live fixture window and attached menus.
        unsafe {
            let root = GetMenu(self.hwnd);
            assert!(!root.is_null());
            assert_eq!(GetMenuItemCount(root), 5);
            assert_ne!(GetMenuState(self.themes, THEME_BASE as u32, 0), u32::MAX);
        }
    }

    #[cfg(test)]
    pub fn theme_checked(&self, id: usize) -> bool {
        // SAFETY: Live fixture submenu and valid command ID.
        unsafe { GetMenuState(self.themes, id as u32, 0) & MF_CHECKED != 0 }
    }
}

#[repr(C)]
struct BrowseInfo {
    owner: Hwnd,
    root: *const c_void,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: Option<unsafe extern "system" fn(Hwnd, u32, isize, isize) -> i32>,
    parameter: isize,
    image: i32,
}

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(info: *mut BrowseInfo) -> *mut c_void;
    fn SHGetPathFromIDListEx(
        pidl: *const c_void,
        path: *mut u16,
        units: u32,
        flags: u32,
    ) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn OleInitialize(reserved: *mut c_void) -> i32;
    fn OleUninitialize();
    fn CoTaskMemFree(memory: *mut c_void);
}

/// Native filesystem-folder picker. Cancellation or an unrepresentable
/// path leaves the current search scope unchanged. No new-folder action.
pub fn choose_folder(owner: Hwnd) -> Option<String> {
    const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
    const BIF_USENEWUI: u32 = 0x0050;
    const BIF_NONEWFOLDERBUTTON: u32 = 0x0200;
    const PATH_UNITS: usize = 32768;
    let mut display = [0u16; 260];
    let title = wide(text::PICK_FOLDER);
    let mut path = vec![0u16; PATH_UNITS];
    // SAFETY: STA initialization is balanced, native buffers outlive the modal
    // call, and the returned shell allocation is freed exactly once.
    unsafe {
        if OleInitialize(null_mut()) < 0 {
            return None;
        }
        let mut info = BrowseInfo {
            owner,
            root: null(),
            display_name: display.as_mut_ptr(),
            title: title.as_ptr(),
            flags: BIF_RETURNONLYFSDIRS | BIF_USENEWUI | BIF_NONEWFOLDERBUTTON,
            callback: None,
            parameter: 0,
            image: 0,
        };
        let pidl = SHBrowseForFolderW(&mut info);
        let ok = !pidl.is_null()
            && SHGetPathFromIDListEx(pidl, path.as_mut_ptr(), PATH_UNITS as u32, 0) != 0;
        if !pidl.is_null() {
            CoTaskMemFree(pidl);
        }
        OleUninitialize();
        if !ok {
            return None;
        }
    }
    let end = path.iter().position(|&unit| unit == 0)?;
    let selected = String::from_utf16(&path[..end]).ok()?;
    (!selected.is_empty()).then_some(selected)
}
