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
pub const REVEAL: usize = 306;
const FILE_BAR: usize = 1001;
const EDIT_BAR: usize = 1002;
const VIEW_BAR: usize = 1003;
const TOOLS_BAR: usize = 1004;
const HELP_BAR: usize = 1005;
const THEME_POPUP: usize = 1011;
const METHOD_POPUP: usize = 1012;
const CACHE_POPUP: usize = 1013;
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
    fn GetMenu(hwnd: Hwnd) -> Handle;
    fn SetMenuItemInfoW(
        menu: Handle,
        item: u32,
        by_position: i32,
        info: *const MenuItemInfo,
    ) -> i32;
    fn GetMenuItemInfoW(menu: Handle, item: u32, by_position: i32, info: *mut MenuItemInfo) -> i32;
    fn SetMenuInfo(menu: Handle, info: *const MenuInfo) -> i32;
    fn GetSysColorBrush(index: i32) -> Handle;
    fn GetMenuItemCount(menu: Handle) -> i32;
    #[cfg(test)]
    fn GetMenuState(menu: Handle, id: u32, flags: u32) -> u32;
}

#[repr(C)]
struct MenuItemInfo {
    size: u32,
    mask: u32,
    kind: u32,
    state: u32,
    id: u32,
    submenu: Handle,
    checked: Handle,
    unchecked: Handle,
    data: usize,
    text: *mut u16,
    chars: u32,
    bitmap: Handle,
}

impl Default for MenuItemInfo {
    fn default() -> Self {
        Self {
            size: 0,
            mask: 0,
            kind: 0,
            state: 0,
            id: 0,
            submenu: null_mut(),
            checked: null_mut(),
            unchecked: null_mut(),
            data: 0,
            text: null_mut(),
            chars: 0,
            bitmap: null_mut(),
        }
    }
}

#[repr(C)]
struct MenuInfo {
    size: u32,
    mask: u32,
    style: u32,
    max_height: u32,
    brush: Handle,
    help_id: u32,
    data: usize,
}

/// Canonical labels for native owner-draw, including the menu bar and submenus.
pub fn label(id: usize) -> Option<(&'static str, bool, bool)> {
    let value = match id {
        FILE_BAR => text::MENU_FILE,
        EDIT_BAR => text::MENU_EDIT,
        VIEW_BAR => text::MENU_VIEW,
        TOOLS_BAR => text::MENU_TOOLS,
        HELP_BAR => text::MENU_HELP,
        THEME_POPUP => text::MENU_THEME,
        METHOD_POPUP => text::MENU_AUTO,
        CACHE_POPUP => text::MENU_CACHE,
        GENERAL => text::GENERAL,
        BROWSE => text::BROWSE,
        REFRESH => text::START,
        STOP => text::STOP,
        EXIT => text::MENU_EXIT,
        REVEAL => text::REVEAL,
        FOCUS => text::MENU_FOCUS,
        COPY => text::MENU_COPY,
        PASTE => text::MENU_PASTE,
        CLEAR => text::MENU_CLEAR,
        THEME_BASE..=THEME_LAST => text::THEME_OPTIONS[id - THEME_BASE],
        METHOD_BASE..=METHOD_LAST => text::METHOD_OPTIONS[id - METHOD_BASE],
        THEME_SETTINGS => text::MENU_THEME_SETTINGS,
        THEME_RESET => text::RESET_THEME,
        CACHE_BASE..=CACHE_LAST => text::CACHE_OPTIONS[id - CACHE_BASE],
        CACHE_DELETE => text::CACHE_DELETE,
        NETWORK => text::NETWORK_OPTION,
        HELP => text::MENU_HELP_USAGE,
        ABOUT => text::MENU_ABOUT,
        _ => return None,
    };
    Some((
        value,
        (FILE_BAR..=HELP_BAR).contains(&id),
        id >= THEME_POPUP,
    ))
}

pub fn set_background(hwnd: Hwnd, brush: Option<Handle>) -> bool {
    // SAFETY: The menu is attached to this HWND. The render state owns the
    // non-stock brush until replaced or the native window is destroyed.
    unsafe {
        let menu = GetMenu(hwnd);
        if menu.is_null() {
            return true;
        }
        let info = MenuInfo {
            size: std::mem::size_of::<MenuInfo>() as u32,
            mask: 0x80000002,
            style: 0,
            max_height: 0,
            brush: brush.unwrap_or_else(|| GetSysColorBrush(4)),
            help_id: 0,
            data: 0,
        };
        SetMenuInfo(menu, &info) != 0
    }
}

/// Preserve access keys for owner-drawn native menus.
pub fn mnemonic(menu: Handle, character: u16) -> Option<isize> {
    let key = char::from_u32(u32::from(character))?
        .to_lowercase()
        .next()?;
    let mut matches = Vec::new();
    // SAFETY: WM_MENUCHAR supplies the active native menu, read by position.
    unsafe {
        for index in 0..GetMenuItemCount(menu) {
            let mut info = MenuItemInfo {
                size: std::mem::size_of::<MenuItemInfo>() as u32,
                mask: 0x21,
                ..MenuItemInfo::default()
            };
            if GetMenuItemInfoW(menu, index as u32, 1, &mut info) == 0 || info.state & 3 != 0 {
                continue;
            }
            if let Some((text, _, _)) = label(info.data) {
                let access = text
                    .split_once('&')
                    .and_then(|(_, tail)| tail.chars().next());
                if access.and_then(|c| c.to_lowercase().next()) == Some(key) {
                    matches.push(index as isize);
                }
            }
        }
    }
    matches
        .first()
        .map(|index| index | (if matches.len() == 1 { 2 } else { 3 } << 16))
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

    fn owner_draw_last(&self, id: usize) -> Option<()> {
        // SAFETY: The just-appended item exists. Item data is a numeric key,
        // not a borrowed pointer; the native string remains on the menu.
        unsafe {
            let index = GetMenuItemCount(self.0) - 1;
            let info = MenuItemInfo {
                size: std::mem::size_of::<MenuItemInfo>() as u32,
                mask: 0x0120,
                kind: 0x0100,
                data: id,
                ..MenuItemInfo::default()
            };
            (index >= 0 && SetMenuItemInfoW(self.0, index as u32, 1, &info) != 0).then_some(())
        }
    }

    fn item(&self, id: usize, label: &str) -> Option<()> {
        // SAFETY: Valid menu and a synchronous NUL-terminated label.
        (unsafe { AppendMenuW(self.0, 0, id, wide(label).as_ptr()) } != 0).then_some(())?;
        self.owner_draw_last(id)
    }

    fn separator(&self) -> Option<()> {
        // SAFETY: Separator takes no string or command ID.
        (unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, null()) } != 0).then_some(())
    }

    fn popup(&self, mut child: Self, id: usize, label: &str) -> Option<Handle> {
        let handle = child.0;
        // SAFETY: On success the parent owns the submenu; failure retains child ownership.
        if unsafe { AppendMenuW(self.0, MF_POPUP, handle as usize, wide(label).as_ptr()) } == 0 {
            return None;
        }
        child.0 = null_mut();
        self.owner_draw_last(id)?;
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
    root: Handle,
    detached: bool,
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
        file.item(REVEAL, text::REVEAL)?;
        file.separator()?;
        file.item(EXIT, text::MENU_EXIT)?;
        let file = root.popup(file, FILE_BAR, text::MENU_FILE)?;

        let edit = Owned::new(true)?;
        edit.item(FOCUS, text::MENU_FOCUS)?;
        edit.item(COPY, text::MENU_COPY)?;
        edit.item(PASTE, text::MENU_PASTE)?;
        edit.item(CLEAR, text::MENU_CLEAR)?;
        root.popup(edit, EDIT_BAR, text::MENU_EDIT)?;

        let view = Owned::new(true)?;
        let themes = Owned::new(true)?;
        for (i, label) in text::THEME_OPTIONS.iter().enumerate() {
            themes.item(THEME_BASE + i, label)?;
        }
        let themes = view.popup(themes, THEME_POPUP, text::MENU_THEME)?;
        let methods = Owned::new(true)?;
        for (i, label) in text::METHOD_OPTIONS.iter().enumerate() {
            methods.item(METHOD_BASE + i, label)?;
        }
        let methods = view.popup(methods, METHOD_POPUP, text::MENU_AUTO)?;
        view.item(THEME_SETTINGS, text::MENU_THEME_SETTINGS)?;
        view.item(THEME_RESET, text::RESET_THEME)?;
        let view = root.popup(view, VIEW_BAR, text::MENU_VIEW)?;

        let tools = Owned::new(true)?;
        let cache = Owned::new(true)?;
        for (i, label) in text::CACHE_OPTIONS.iter().enumerate() {
            cache.item(CACHE_BASE + i, label)?;
        }
        let cache = tools.popup(cache, CACHE_POPUP, text::MENU_CACHE)?;
        tools.item(CACHE_DELETE, text::CACHE_DELETE)?;
        tools.item(NETWORK, text::NETWORK_OPTION)?;
        let tools = root.popup(tools, TOOLS_BAR, text::MENU_TOOLS)?;

        let help = Owned::new(true)?;
        help.item(HELP, text::MENU_HELP_USAGE)?;
        help.item(ABOUT, text::MENU_ABOUT)?;
        root.popup(help, HELP_BAR, text::MENU_HELP)?;

        // SAFETY: Successful SetMenu attaches ownership to this top-level window.
        if unsafe { SetMenu(hwnd, root.0) } == 0 {
            return None;
        }
        let attached = root.0;
        root.0 = null_mut();
        Some(Self {
            hwnd,
            root: attached,
            detached: false,
            file,
            view,
            tools,
            themes,
            methods,
            cache,
        })
    }

    /// Temporarily detach the existing menu; ownership remains here until restored.
    pub fn set_visible(&mut self, visible: bool) -> bool {
        if visible != self.detached {
            return true;
        }
        let handle = if visible { self.root } else { null_mut() };
        // SAFETY: Menu and window belong to the same live UI thread.
        if unsafe { SetMenu(self.hwnd, handle) } == 0 {
            return false;
        }
        self.detached = !visible;
        unsafe { DrawMenuBar(self.hwnd) };
        true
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

    pub fn search_state(
        &self,
        busy: bool,
        general: bool,
        cache: usize,
        network: bool,
        reveal: bool,
    ) {
        // SAFETY: Menu handles belong to the live top-level window; IDs are fixed.
        unsafe {
            for id in [GENERAL, BROWSE, REFRESH] {
                EnableMenuItem(self.file, id as u32, if busy { MF_GRAYED } else { 0 });
            }
            EnableMenuItem(self.file, REVEAL as u32, if reveal { 0 } else { MF_GRAYED });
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

impl Drop for Menu {
    fn drop(&mut self) {
        if self.detached {
            // SAFETY: Only a detached menu is still owned by this guard.
            unsafe { DestroyMenu(self.root) };
        }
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
    #[cfg(not(test))]
    fn SHParseDisplayName(
        name: *const u16,
        bind: Handle,
        pidl: *mut Handle,
        mask: u32,
        attrs: *mut u32,
    ) -> i32;
    #[cfg(not(test))]
    fn ILClone(pidl: Handle) -> Handle;
    #[cfg(not(test))]
    fn ILRemoveLastID(pidl: Handle) -> i32;
    #[cfg(not(test))]
    fn ILFindLastID(pidl: Handle) -> Handle;
    #[cfg(not(test))]
    fn ILFree(pidl: Handle);
    #[cfg(not(test))]
    fn SHOpenFolderAndSelectItems(
        folder: Handle,
        count: u32,
        items: *const Handle,
        flags: u32,
    ) -> i32;
    fn SHBrowseForFolderW(info: *mut BrowseInfo) -> *mut c_void;
    fn SHGetPathFromIDListEx(pidl: *const c_void, path: *mut u16, units: u32, flags: u32) -> i32;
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

/// Explicit selection action only. The caller rechecks the scoped search
/// before arriving here. Never runs a document, script, or command string.
pub fn reveal(path: &std::path::Path, cancel: &std::sync::atomic::AtomicBool) -> bool {
    use std::sync::atomic::Ordering;
    if cancel.load(Ordering::Relaxed) {
        return false;
    }
    #[cfg(test)]
    {
        // CI must not launch an interactive Explorer instance.
        path.is_absolute()
    }
    #[cfg(not(test))]
    {
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: The worker initializes COM, owns the full PIDL and cloned
        // parent, and uses the relative child while the full PIDL is alive.
        unsafe {
            if OleInitialize(null_mut()) < 0 {
                return false;
            }
            let mut full = null_mut();
            let parsed =
                SHParseDisplayName(name.as_ptr(), null_mut(), &mut full, 0, null_mut()) >= 0;
            let mut ok = false;
            if parsed && !full.is_null() {
                let parent = ILClone(full);
                if !parent.is_null() {
                    if ILRemoveLastID(parent) != 0 && !cancel.load(Ordering::Relaxed) {
                        let child = ILFindLastID(full);
                        if !child.is_null() {
                            ok = SHOpenFolderAndSelectItems(parent, 1, &child, 0) >= 0;
                        }
                    }
                    ILFree(parent);
                }
            }
            if !full.is_null() {
                CoTaskMemFree(full);
            }
            OleUninitialize();
            ok
        }
    }
}
