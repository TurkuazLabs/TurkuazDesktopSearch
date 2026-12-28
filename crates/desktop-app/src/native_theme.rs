// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/native_theme.rs
// Amac: Windows gorunum renkleri ve kullanici tercihlerini uyarlar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05b Windows tema adaptoru.
// Bagimli Oldugu Katman: Windows API

use crate::native::{get_text, wide, Handle, Hwnd};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use turkuaz_desktop_search::theme::{Minute, Palette, Preferences, SystemTheme, Theme};

const SETTINGS_KEY: &str = "Software\\TurkuazLabs\\TurkuazDesktopSearch";
const SETTINGS_VALUE: &str = "AppearanceV1";
const PERSONALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const PERSONALIZE_VALUE: &str = "AppsUseLightTheme";

pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SYSCOLORCHANGE: u32 = 0x0015;
pub const WM_SETTINGCHANGE: u32 = 0x001a;
pub const WM_TIMECHANGE: u32 = 0x001e;
pub const WM_DRAWITEM: u32 = 0x002b;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORLISTBOX: u32 = 0x0134;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const BS_OWNERDRAW: u32 = 0x000b;

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct DrawItem {
    control_type: u32,
    control_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    item_window: Hwnd,
    dc: Handle,
    rect: Rect,
    item_data: usize,
}

#[repr(C)]
struct HighContrast {
    size: u32,
    flags: u32,
    scheme: *mut u16,
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        key: Handle,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        key: Handle,
        subkey: *const u16,
        value: *const u16,
        value_type: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
    #[cfg(test)]
    fn RegDeleteKeyW(key: Handle, subkey: *const u16) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(time: *mut u16);
}

#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
    fn GetSysColor(index: i32) -> u32;
    fn GetSysColorBrush(index: i32) -> Handle;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn FrameRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn DrawFocusRect(dc: Handle, rect: *const Rect) -> i32;
    fn DrawTextW(dc: Handle, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    fn RedrawWindow(hwnd: Hwnd, rect: *const Rect, region: Handle, flags: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attribute: u32, value: *const c_void, size: u32) -> i32;
}

fn current_user() -> Handle {
    // HKEY_CURRENT_USER is a predefined, sign-extended pseudo-handle.
    0x80000001u32 as i32 as isize as Handle
}

fn read_dword(key: &str, value: &str) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    // SAFETY: Predefined current-user key, NUL-terminated strings, writable DWORD.
    let status = unsafe {
        RegGetValueW(
            current_user(),
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            0x00000010,
            null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    (status == 0 && size == 4).then_some(data)
}

fn write_dword(key: &str, value: &str, data: u32) -> bool {
    // SAFETY: Writes one DWORD into the explicitly named current-user settings key.
    unsafe {
        RegSetKeyValueW(
            current_user(),
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            4,
            (&data as *const u32).cast(),
            4,
        ) == 0
    }
}

pub fn load_preferences() -> Preferences {
    read_dword(SETTINGS_KEY, SETTINGS_VALUE)
        .and_then(Preferences::decode)
        .unwrap_or_default()
}

// @dev-id TDS-THEME-002
// @purpose Store only the current user's versioned appearance preference.
// @reason Theme changes must not persist indexed paths or other user data.
// @contract A single validated DWORD write; no elevation or network.
pub fn save_preferences(preferences: Preferences) -> bool {
    write_dword(SETTINGS_KEY, SETTINGS_VALUE, preferences.encode())
}

pub fn os_theme() -> Option<SystemTheme> {
    // Supported as a best-effort adapter; an absent or unexpected value uses time fallback.
    match read_dword(PERSONALIZE_KEY, PERSONALIZE_VALUE) {
        Some(0) => Some(SystemTheme::Dark),
        Some(1) => Some(SystemTheme::Light),
        _ => None,
    }
}

pub fn local_minute() -> Minute {
    let mut time = [0u16; 8]; // SYSTEMTIME: hour at index 4, minute at index 5.
                              // SAFETY: Eight writable u16 fields have the documented SYSTEMTIME layout.
    unsafe { GetLocalTime(time.as_mut_ptr()) };
    Minute::from_hm(time[4], time[5]).unwrap_or_else(|| Minute::from_hm(0, 0).unwrap())
}

pub fn use_system_colors() -> bool {
    let mut contrast = HighContrast {
        size: std::mem::size_of::<HighContrast>() as u32,
        flags: 0,
        scheme: null_mut(),
    };
    // SAFETY: Correct HIGHCONTRAST buffer and documented SPI_GETHIGHCONTRAST action.
    let success = unsafe {
        SystemParametersInfoW(
            0x0042,
            contrast.size,
            (&mut contrast as *mut HighContrast).cast(),
            0,
        )
    };
    success == 0 || contrast.flags & 1 != 0
}

fn colorref(rgb: u32) -> u32 {
    ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff)
}

struct Brush(Handle);

impl Brush {
    fn new(rgb: u32) -> Option<Self> {
        // SAFETY: Creates an exclusively owned GDI brush from a COLORREF.
        let handle = unsafe { CreateSolidBrush(colorref(rgb)) };
        if handle.is_null() {
            None
        } else {
            Some(Self(handle))
        }
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        // SAFETY: Only this owner deletes this non-stock brush. It is not selected into a DC.
        unsafe { DeleteObject(self.0) };
    }
}

pub struct Paint {
    palette: Palette,
    background: Brush,
    surface: Brush,
    muted: Brush,
    primary: Brush,
    border: Brush,
    focus: Brush,
}

impl Paint {
    pub fn new(theme: Theme) -> Option<Self> {
        let palette = theme.palette();
        Some(Self {
            background: Brush::new(palette.background)?,
            surface: Brush::new(palette.surface)?,
            muted: Brush::new(palette.surface_muted)?,
            primary: Brush::new(palette.primary)?,
            border: Brush::new(palette.border)?,
            focus: Brush::new(palette.focus)?,
            palette,
        })
    }

    /// Called only for recognized native control-color messages on the window thread.
    pub fn control_color(&self, dc: Handle, surface: bool, disabled: bool) -> isize {
        let (background, brush) = if surface {
            (self.palette.surface, self.surface.0)
        } else {
            (self.palette.background, self.background.0)
        };
        let text = if disabled {
            self.palette.text_muted
        } else {
            self.palette.text
        };
        // SAFETY: The caller supplies the live message DC. The brush outlives painting.
        unsafe {
            SetTextColor(dc, colorref(text));
            SetBkColor(dc, colorref(background));
        }
        brush as isize
    }

    pub fn erase(&self, hwnd: Hwnd, dc: Handle) -> bool {
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: A live window/DC and initialized rectangle; FillRect does not retain it.
        unsafe {
            GetClientRect(hwnd, &mut rect) != 0 && FillRect(dc, &rect, self.background.0) != 0
        }
    }
}

pub fn redraw(hwnd: Hwnd, theme: Option<Theme>) {
    let dark = i32::from(theme == Some(Theme::Dark));
    // SAFETY: Live window and four-byte BOOL. Older Windows may reject this
    // optional title-bar attribute; the system title bar then stays unchanged.
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4);
        RedrawWindow(hwnd, null(), null_mut(), 0x0085);
    }
}

/// # Safety
/// lparam must be the live DRAWITEMSTRUCT supplied by WM_DRAWITEM.
pub unsafe fn draw_button(paint: Option<&Paint>, lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    // SAFETY: The window procedure calls this only for synchronous WM_DRAWITEM.
    let item = unsafe { &*(lparam as *const DrawItem) };
    if item.control_type != 4 || item.dc.is_null() || item.item_window.is_null() {
        return false;
    }
    let disabled = item.item_state & 0x0004 != 0;
    let pressed = item.item_state & 0x0001 != 0;
    let hot = item.item_state & 0x0040 != 0;
    let focused = item.item_state & 0x0010 != 0 && item.item_state & 0x0200 == 0;
    let label = wide(&get_text(item.item_window));
    let mut rect = item.rect;
    // SAFETY: All DC and window handles come from the current draw message.
    // Native system brushes are borrowed; owned brushes live in Paint.
    unsafe {
        let (background, foreground, border, focus) = if let Some(p) = paint {
            let (brush, text) = if disabled {
                (p.muted.0, p.palette.text_muted)
            } else if pressed {
                (p.primary.0, p.palette.on_primary)
            } else if hot {
                (p.muted.0, p.palette.text)
            } else {
                (p.surface.0, p.palette.text)
            };
            (brush, colorref(text), p.border.0, p.focus.0)
        } else {
            let (bg, fg) = if disabled {
                (15, 17)
            } else if pressed {
                (13, 14)
            } else {
                (15, 18)
            };
            (
                GetSysColorBrush(bg),
                GetSysColor(fg),
                GetSysColorBrush(6),
                GetSysColorBrush(8),
            )
        };
        FillRect(item.dc, &rect, background);
        FrameRect(item.dc, &rect, border);
        let old_mode = SetBkMode(item.dc, 1);
        let old_color = SetTextColor(item.dc, foreground);
        let flags = 0x0025
            | if item.item_state & 0x0100 != 0 {
                0x00100000
            } else {
                0
            };
        DrawTextW(item.dc, label.as_ptr(), -1, &mut rect, flags);
        SetTextColor(item.dc, old_color);
        SetBkMode(item.dc, old_mode);
        if focused {
            rect.left += 3;
            rect.top += 3;
            rect.right -= 3;
            rect.bottom -= 3;
            if rect.right > rect.left && rect.bottom > rect.top {
                FrameRect(item.dc, &rect, focus);
                DrawFocusRect(item.dc, &rect);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_palette_brushes_and_abi() {
        assert_eq!(colorref(0x123456), 0x563412);
        assert_eq!(std::mem::size_of::<Rect>(), 16);
        assert_eq!(
            std::mem::size_of::<DrawItem>(),
            if cfg!(target_pointer_width = "64") {
                64
            } else {
                48
            }
        );
        assert_eq!(
            std::mem::size_of::<HighContrast>(),
            if cfg!(target_pointer_width = "64") {
                16
            } else {
                12
            }
        );
        for theme in [Theme::Light, Theme::Dark, Theme::Turkuaz] {
            assert!(Paint::new(theme).is_some());
        }
    }

    #[test]
    fn isolated_registry_roundtrip() {
        let key = format!("Software\\TurkuazDesktopSearch-Test-{}", std::process::id());
        let value = Preferences::default().encode();
        let written = write_dword(&key, SETTINGS_VALUE, value);
        let read = read_dword(&key, SETTINGS_VALUE);
        // SAFETY: Deletes only the isolated per-test key, never the real preferences.
        let removed = unsafe { RegDeleteKeyW(current_user(), wide(&key).as_ptr()) };
        assert!(written);
        assert_eq!(
            read.and_then(Preferences::decode),
            Some(Preferences::default())
        );
        assert_eq!(removed, 0);
    }
}
