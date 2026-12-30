// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/native.rs
// Amac: Win32 ABI ve guvenli yardimcilari ayirir.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Windows API

//! Minimal Win32 bindings for the native window. All pointers are scoped to calls.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Component, Path, Prefix};
use std::ptr::{null, null_mut};

pub type Handle = *mut c_void;
pub type Hwnd = Handle;
pub type WindowProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

#[repr(C)]
pub struct WindowClass {
    pub style: u32,
    pub proc: Option<WindowProc>,
    pub class_extra: i32,
    pub window_extra: i32,
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: *const u16,
    pub class_name: *const u16,
}

#[repr(C)]
#[derive(Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct Msg {
    pub hwnd: Hwnd,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub pt: Point,
    pub private: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct MinMaxInfo {
    pub reserved: Point,
    pub max_size: Point,
    pub max_position: Point,
    pub min_track_size: Point,
    pub max_track_size: Point,
}

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_CLOSE: u32 = 0x0010;
pub const EN_CHANGE: usize = 0x0300;
pub const LB_ADDSTRING: u32 = 0x0180;
pub const LB_RESETCONTENT: u32 = 0x0184;
pub const LB_GETCURSEL: u32 = 0x0188;
pub const LB_SETITEMHEIGHT: u32 = 0x01A0;
pub const LB_SETITEMDATA: u32 = 0x019A;
pub const LBS_NOTIFY: u32 = 0x0001;
pub const LBS_OWNERDRAWFIXED: u32 = 0x0010;
pub const LBS_HASSTRINGS: u32 = 0x0040;
pub const EM_SETLIMITTEXT: u32 = 0x00C5;
pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF0000;
pub const WS_CHILD: u32 = 0x40000000;
pub const WS_VISIBLE: u32 = 0x10000000;
pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const SS_CENTER: u32 = 0x0001;
pub const WS_TABSTOP: u32 = 0x00010000;
pub const WS_VSCROLL: u32 = 0x00200000;
pub const WS_BORDER: u32 = 0x00800000;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
pub const CW_USEDEFAULT: i32 = i32::MIN;

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(class: *const WindowClass) -> u16;
    pub fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Handle,
        parameter: *mut c_void,
    ) -> Hwnd;
    pub fn DefWindowProcW(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
    pub fn DestroyWindow(hwnd: Hwnd) -> i32;
    pub fn ShowWindow(hwnd: Hwnd, command: i32) -> i32;
    pub fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> isize;
    pub fn IsDialogMessageW(hwnd: Hwnd, msg: *mut Msg) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    pub fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    pub fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    pub fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
    pub fn SendMessageW(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
    pub fn MoveWindow(hwnd: Hwnd, x: i32, y: i32, width: i32, height: i32, repaint: i32) -> i32;
    pub fn EnableWindow(hwnd: Hwnd, enable: i32) -> i32;
    pub fn IsWindowEnabled(hwnd: Hwnd) -> i32;
    pub fn SetFocus(hwnd: Hwnd) -> Hwnd;
    pub fn SetTimer(hwnd: Hwnd, id: usize, milliseconds: u32, callback: *const c_void) -> usize;
    pub fn PostMessageW(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> i32;
    pub fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    pub fn MessageBoxW(hwnd: Hwnd, text: *const u16, title: *const u16, kind: u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetCurrentProcess() -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn GetStockObject(index: i32) -> Handle;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        output: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        class: u32,
        information: *mut c_void,
        size: u32,
        returned: *mut u32,
    ) -> i32;
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn notice(text: &str) {
    // SAFETY: Both strings remain alive for the synchronous native call.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide(crate::text::TITLE).as_ptr(),
            0x10,
        );
    }
}

// @dev-id TDS-WIN-001
// @purpose Refuse elevated or unverifiable process tokens.
// @reason A normal desktop UI must not disclose data using administrator rights.
// @contract Failure to obtain elevation information is treated as unsafe.
pub fn normal_token() -> bool {
    // SAFETY: Valid output buffers, pseudo process handle and owned token handle.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), 0x0008, &mut token) == 0 {
            return false;
        }
        let mut elevated = 0u32;
        let mut returned = 0u32;
        let result = GetTokenInformation(
            token,
            20,
            (&mut elevated as *mut u32).cast(),
            4,
            &mut returned,
        );
        CloseHandle(token);
        result != 0 && returned == 4 && elevated == 0
    }
}

pub fn disk_drive_type(path: &Path) -> Option<u32> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return None;
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: root is a null-terminated drive root.
    Some(unsafe { GetDriveTypeW(root.as_ptr()) })
}

/// Enumerate only ordinary, mounted fixed drive letters. No network,
/// removable or optical media are queried by the default general mode.
pub fn fixed_roots() -> Option<Vec<std::path::PathBuf>> {
    // SAFETY: No pointers or caller-owned state in this system call.
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        return None;
    }
    let roots = (0..26)
        .filter(|&bit| mask & (1 << bit) != 0)
        .map(|bit| std::path::PathBuf::from(format!("{}:\\", char::from(b'A' + bit as u8))))
        .filter(|root| fixed_drive(root))
        .collect();
    Some(roots)
}

pub fn fixed_drive(path: &Path) -> bool {
    disk_drive_type(path) == Some(3)
}

thread_local! {
    static FONT: RefCell<Option<(Hwnd, Handle)>> = const { RefCell::new(None) };
}

pub fn init_font(hwnd: Hwnd) {
    // SAFETY: Own the font until the top-level window and children are gone.
    let font = unsafe {
        CreateFontW(
            -15,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        )
    };
    if !font.is_null() {
        FONT.with(|slot| {
            slot.replace(Some((hwnd, font)));
        });
    }
}

pub fn clear_font(hwnd: Hwnd) {
    FONT.with(|slot| {
        if slot
            .borrow()
            .as_ref()
            .is_some_and(|(owner, _)| *owner == hwnd)
        {
            if let Some((_, font)) = slot.replace(None) {
                // SAFETY: Called after native child destruction.
                unsafe { DeleteObject(font) };
            }
        }
    });
}

pub fn child(
    parent: Hwnd,
    instance: Handle,
    class: &str,
    label: &str,
    id: usize,
    style: u32,
) -> Hwnd {
    // SAFETY: Parent and instance belong to this thread; the strings live through creation.
    unsafe {
        let window = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            parent,
            id as Handle,
            instance,
            null_mut(),
        );
        if !window.is_null() {
            let font = FONT
                .with(|slot| {
                    slot.borrow()
                        .as_ref()
                        .filter(|(owner, _)| *owner == parent)
                        .map(|(_, font)| *font)
                })
                .unwrap_or_else(|| GetStockObject(17));
            SendMessageW(window, WM_SETFONT, font as usize, 1);
        }
        window
    }
}

pub fn set_text(hwnd: Hwnd, text: &str) {
    // SAFETY: NUL-terminated string lives through the synchronous call.
    unsafe {
        SetWindowTextW(hwnd, wide(text).as_ptr());
    }
}

pub fn get_text(hwnd: Hwnd) -> String {
    // SAFETY: The allocated buffer includes one unit for the terminating NUL.
    unsafe {
        let size = GetWindowTextLengthW(hwnd).clamp(0, 32767) + 1;
        let mut buffer = vec![0u16; size as usize];
        let len = GetWindowTextW(hwnd, buffer.as_mut_ptr(), size).max(0) as usize;
        String::from_utf16_lossy(&buffer[..len])
    }
}

pub fn clear_list(hwnd: Hwnd) {
    // SAFETY: A standard list-box message with no borrowed pointer.
    unsafe {
        SendMessageW(hwnd, LB_RESETCONTENT, 0, 0);
    }
}

pub fn add_result(hwnd: Hwnd, path: &Path, folder: bool) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let units: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: The standard string list box copies the supplied NUL-terminated path.
    unsafe {
        let row = SendMessageW(hwnd, LB_ADDSTRING, 0, units.as_ptr() as isize);
        row >= 0 && SendMessageW(hwnd, LB_SETITEMDATA, row as usize, isize::from(folder)) >= 0
    }
}

pub fn register(instance: Handle, class: &[u16], proc: WindowProc) -> bool {
    // SAFETY: Class name remains valid during registration, shared cursor/brush are system resources.
    unsafe {
        RegisterClassW(&WindowClass {
            style: 0,
            proc: Some(proc),
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: null_mut(),
            cursor: LoadCursorW(null_mut(), 32512usize as *const u16),
            background: 6usize as Handle,
            menu: null(),
            class_name: class.as_ptr(),
        }) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_layout_and_utf16() {
        assert_eq!(std::mem::size_of::<Point>(), 8);
        assert_eq!(std::mem::size_of::<MinMaxInfo>(), 40);
        assert_eq!(
            std::mem::size_of::<Msg>(),
            if cfg!(target_pointer_width = "64") {
                48
            } else {
                32
            }
        );
        assert_eq!(
            std::mem::size_of::<WindowClass>(),
            if cfg!(target_pointer_width = "64") {
                72
            } else {
                40
            }
        );
        assert_eq!(wide("Çığ"), vec![0x00c7, 0x0131, 0x011f, 0]);
    }
}
